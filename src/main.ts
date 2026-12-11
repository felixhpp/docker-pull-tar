import { createApp } from "vue";
import App from "./App.vue";
import { applyTheme, getStoredTheme } from "./theme";
import "./style.css";

applyTheme(getStoredTheme());
createApp(App).mount("#app");
