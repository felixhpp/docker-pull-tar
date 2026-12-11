export type ThemeMode = "system" | "light" | "dark";

const STORAGE_KEY = "dockerpull-theme";
const media = window.matchMedia("(prefers-color-scheme: dark)");

export function getStoredTheme(): ThemeMode {
  try {
    const value = localStorage.getItem(STORAGE_KEY);
    if (value === "light" || value === "dark" || value === "system") {
      return value;
    }
  } catch {
    // 存储不可用时回退到跟随系统
  }
  return "system";
}

export function applyTheme(mode: ThemeMode): void {
  const isDark = mode === "dark" || (mode === "system" && media.matches);
  const root = document.documentElement;
  root.dataset.theme = isDark ? "dark" : "light";
  root.style.colorScheme = isDark ? "dark" : "light";
}

export function setTheme(mode: ThemeMode): void {
  try {
    localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // 存储不可用时仅应用主题
  }
  applyTheme(mode);
}

export function watchSystemTheme(callback: () => void): () => void {
  media.addEventListener("change", callback);
  return () => media.removeEventListener("change", callback);
}
