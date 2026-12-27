import init from "/panel.js";
// Only display preferences live across browser sessions. Apply before WASM starts.
try {
  const html = document.documentElement;
  const theme = localStorage.getItem("campfire-appearance");
  if (theme === "dark" || theme === "light") html.dataset.theme = theme;
  if (localStorage.getItem("campfire-sidebar") === "compact") html.dataset.rail = "compact";
} catch { /* Local storage can be disabled in a private window. */ }
init().catch(() => { document.querySelector("#app").textContent = "无法加载管理台，请刷新页面或检查管理服务。"; });
