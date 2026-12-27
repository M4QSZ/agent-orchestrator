let lastNavbarWidth = 0;

function isPopoverOpen(el) {
  try {
    return el.matches(":popover-open");
  } catch {
    return el.classList.contains(":popover-open");
  }
}

export function syncNavbarLayout(force = false) {
  const header = document.getElementById("site-header");
  const inner = header?.querySelector(".topbar-inner");
  const menu = document.getElementById("site-menu");
  const menuBtn = header?.querySelector(".menu-button");
  if (!header || !inner || !menu) return;

  const width = inner.clientWidth;
  const wasWide = header.classList.contains("is-wide");
  if (!force && (width === lastNavbarWidth || (!wasWide && width < lastNavbarWidth))) {
    lastNavbarWidth = width;
    return;
  }
  lastNavbarWidth = width;

  const wasOpen = !wasWide && menu.hasAttribute("popover") && isPopoverOpen(menu);
  header.classList.add("is-measuring", "is-wide");
  menu.removeAttribute("popover");
  const fitsWide = inner.scrollWidth <= inner.clientWidth + 1;

  if (!fitsWide) {
    header.classList.remove("is-wide");
    menu.setAttribute("popover", "auto");
    if (wasOpen && typeof menu.showPopover === "function") {
      try { menu.showPopover(); } catch {}
    }
  } else if (menuBtn) {
    menuBtn.setAttribute("aria-expanded", "false");
  }

  requestAnimationFrame(() => header.classList.remove("is-measuring"));
}

export function setupResponsiveNavbar() {
  const header = document.getElementById("site-header");
  const menu = document.getElementById("site-menu");
  const menuBtn = header?.querySelector(".menu-button");
  if (!header || !menu) return;

  // Graceful local fallback for older browsers without native Popover API (no external CDN polyfill).
  if (!Object.hasOwn(HTMLElement.prototype, "popover") && menuBtn) {
    menuBtn.addEventListener("click", () => {
      if (!menu.hasAttribute("popover")) return;
      const open = menu.classList.toggle(":popover-open");
      menuBtn.setAttribute("aria-expanded", String(open));
    });
  }

  menu.addEventListener("toggle", (event) => {
    if (menuBtn) menuBtn.setAttribute("aria-expanded", String(event.newState === "open"));
  });

  menu.querySelectorAll("a[href^='#']").forEach((link) => {
    link.addEventListener("click", () => {
      if (menu.hasAttribute("popover") && isPopoverOpen(menu)) {
        if (typeof menu.hidePopover === "function") {
          menu.hidePopover();
        } else {
          menu.classList.remove(":popover-open");
          if (menuBtn) menuBtn.setAttribute("aria-expanded", "false");
        }
      }
    });
  });

  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => syncNavbarLayout(false));
    ro.observe(header);
    ro.observe(header.querySelector(".topbar-inner"));
  }
  document.fonts.ready.then(() => syncNavbarLayout(true));
  window.addEventListener("resize", () => syncNavbarLayout(false));
  syncNavbarLayout(true);
}

export function setupHeaderScroll() {
  const header = document.getElementById("site-header");
  let lastGlass;
  const syncGlass = () => {
    const glass = window.scrollY > 24;
    if (lastGlass === glass) return;
    lastGlass = glass;
    header.classList.toggle("scrolled", glass);
  };
  syncGlass();
  window.addEventListener("scroll", syncGlass, { passive: true });
}

export function setupCleanHomeUrl() {
  function cleanHomeUrl() {
    if (location.hash !== "#top") return;
    history.replaceState(history.state, "", location.pathname + location.search);
    // Interrupt any smooth scroll still heading to a previous section.
    window.scrollTo({ top: 0 });
  }
  cleanHomeUrl();
  window.addEventListener("hashchange", cleanHomeUrl);
}
