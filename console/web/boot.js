import init from "/panel.js";
init().catch(() => { document.querySelector("#app").textContent = "无法加载管理台，请刷新页面或检查管理服务。"; });
