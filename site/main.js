(() => {
  "use strict";

  const root = document.documentElement;
  const THEME_KEY = "newenv-theme";
  const CHECKSUM = "453698D4B2C0D14C44E056345E41C5BD085C4E2927A0C9EC80474BFF5872ECB7";

  const previews = {
    overview: {
      title: "NewEnv · 概览",
      src: "assets/img/light.png",
      alt: "NewEnv 概览界面",
      description: "资源占用、运行时、站点和数据库概况一眼可见。"
    },
    environment: {
      title: "NewEnv · 环境",
      src: "assets/img/env.png",
      alt: "NewEnv 环境管理界面",
      description: "按运行时查看已安装和可用版本，显式启用、停用或切换，当前状态一目了然。"
    },
    site: {
      title: "NewEnv · 网站",
      src: "assets/img/site.png",
      alt: "NewEnv 网站管理界面",
      description: "集中管理 Nginx、Caddy 和 Tomcat 站点，站点状态、PHP 版本与根目录清晰展示。"
    },
    database: {
      title: "NewEnv · 数据库",
      src: "assets/img/database.png",
      alt: "NewEnv 数据库管理界面",
      description: "初始化并管理 MySQL、MariaDB 和 PostgreSQL 本地实例，统一处理启停、数据库与用户。"
    },
    download: {
      title: "NewEnv · 下载管理",
      src: "assets/img/download.png",
      alt: "NewEnv 下载管理界面",
      description: "查看多任务下载进度、速度、来源与状态，完成后可在任务行直接启用对应版本。"
    },
    logs: {
      title: "NewEnv · 日志",
      src: "assets/img/log.png",
      alt: "NewEnv 日志界面",
      description: "应用日志与错误日志分开查看，支持关键字搜索和一键清空，便于排查环境问题。"
    },
    about: {
      title: "NewEnv · 关于",
      src: "assets/img/about.png",
      alt: "NewEnv 关于界面",
      description: "查看应用版本、项目与第三方声明，以及安装根目录、下载缓存和日志路径。"
    }
  };

  /* Theme ---------------------------------------------------------------- */

  const themeToggle = document.getElementById("theme-toggle");
  const themeMeta = document.querySelector('meta[name="theme-color"]');

  function syncThemeUi() {
    const dark = root.dataset.theme === "dark";
    if (themeToggle) {
      const label = dark ? "切换到浅色主题" : "切换到深色主题";
      themeToggle.setAttribute("aria-label", label);
      themeToggle.setAttribute("title", label);
      themeToggle.setAttribute("aria-pressed", String(dark));
    }
    if (themeMeta) {
      themeMeta.setAttribute("content", dark ? "#0d110e" : "#f5f8f5");
    }
  }

  function setTheme(theme) {
    root.dataset.theme = theme === "dark" ? "dark" : "light";
    try {
      localStorage.setItem(THEME_KEY, root.dataset.theme);
    } catch (_) {
      /* localStorage can be unavailable in private or restricted contexts. */
    }
    syncThemeUi();
  }

  syncThemeUi();

  if (themeToggle) {
    themeToggle.addEventListener("click", () => {
      setTheme(root.dataset.theme === "dark" ? "light" : "dark");
    });
  }

  /* Header & mobile navigation ------------------------------------------- */

  const header = document.querySelector(".site-header");
  const navToggle = document.getElementById("nav-toggle");
  const mobileNav = document.getElementById("mobile-nav");

  function syncHeader() {
    if (header) header.classList.toggle("is-scrolled", window.scrollY > 8);
  }

  function closeMobileNav(restoreFocus = false) {
    if (!navToggle || !mobileNav) return;
    mobileNav.classList.remove("is-open");
    navToggle.setAttribute("aria-expanded", "false");
    navToggle.setAttribute("aria-label", "打开导航菜单");
    if (restoreFocus) navToggle.focus();
  }

  syncHeader();
  window.addEventListener("scroll", syncHeader, { passive: true });

  if (navToggle && mobileNav) {
    navToggle.addEventListener("click", () => {
      const open = !mobileNav.classList.contains("is-open");
      mobileNav.classList.toggle("is-open", open);
      navToggle.setAttribute("aria-expanded", String(open));
      navToggle.setAttribute("aria-label", open ? "关闭导航菜单" : "打开导航菜单");
    });

    mobileNav.addEventListener("click", (event) => {
      if (event.target.closest("a")) closeMobileNav();
    });

    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && mobileNav.classList.contains("is-open")) {
        closeMobileNav(true);
      }
    });

    window.addEventListener("resize", () => {
      if (window.innerWidth > 820) closeMobileNav();
    });
  }

  /* Preview tabs --------------------------------------------------------- */

  const previewTabs = Array.from(document.querySelectorAll(".preview-tab"));
  const previewImage = document.getElementById("preview-image");
  const previewTitle = document.getElementById("preview-title");
  const previewDescription = document.getElementById("preview-description");

  function selectPreview(tab, moveFocus = false) {
    const key = tab.dataset.preview;
    const item = previews[key];
    if (!item || !previewImage) return;

    previewTabs.forEach((itemTab) => {
      const active = itemTab === tab;
      itemTab.classList.toggle("is-active", active);
      itemTab.setAttribute("aria-selected", String(active));
      itemTab.tabIndex = active ? 0 : -1;
    });

    previewImage.src = item.src;
    previewImage.alt = item.alt;
    if (previewTitle) previewTitle.textContent = item.title;
    if (previewDescription) previewDescription.textContent = item.description;
    if (moveFocus) tab.focus();
  }

  if (previewTabs.length > 0) {
    previewTabs.forEach((tab, index) => {
      tab.tabIndex = tab.classList.contains("is-active") ? 0 : -1;

      tab.addEventListener("click", () => selectPreview(tab));

      tab.addEventListener("keydown", (event) => {
        let nextIndex = null;
        if (event.key === "ArrowRight") nextIndex = (index + 1) % previewTabs.length;
        if (event.key === "ArrowLeft") nextIndex = (index - 1 + previewTabs.length) % previewTabs.length;
        if (event.key === "Home") nextIndex = 0;
        if (event.key === "End") nextIndex = previewTabs.length - 1;
        if (nextIndex === null) return;
        event.preventDefault();
        selectPreview(previewTabs[nextIndex], true);
      });
    });
  }

  /* Checksum copy -------------------------------------------------------- */

  const copyButton = document.getElementById("copy-checksum");

  function fallbackCopy(text) {
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.top = "-1000px";
    textarea.style.opacity = "0";
    document.body.appendChild(textarea);
    textarea.select();
    let copied = false;
    try {
      copied = document.execCommand("copy");
    } catch (_) {
      copied = false;
    }
    textarea.remove();
    return copied;
  }

  async function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (_) {
        return fallbackCopy(text);
      }
    }
    return fallbackCopy(text);
  }

  if (copyButton) {
    let resetTimer = null;
    copyButton.addEventListener("click", async () => {
      const value = copyButton.dataset.checksum || CHECKSUM;
      const copied = await copyText(value);
      window.clearTimeout(resetTimer);
      copyButton.textContent = copied ? "已复制" : "复制失败";
      copyButton.classList.toggle("is-copied", copied);
      copyButton.setAttribute("aria-label", copied ? "SHA-256 已复制" : "复制失败，请手动选择上方校验值");
      if (!copied) {
        const valueElement = document.querySelector(".checksum-value");
        if (valueElement) {
          const range = document.createRange();
          range.selectNodeContents(valueElement);
          const selection = window.getSelection();
          if (selection) {
            selection.removeAllRanges();
            selection.addRange(range);
          }
        }
      }
      resetTimer = window.setTimeout(() => {
        copyButton.textContent = "复制 SHA-256";
        copyButton.classList.remove("is-copied");
        copyButton.setAttribute("aria-label", "复制 SHA-256");
      }, 1800);
    });
  }
})();
