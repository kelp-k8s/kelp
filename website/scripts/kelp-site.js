(() => {
  /* Tab switchers (workbench, diff zones, config views, install methods) */
  document.querySelectorAll('[data-tabs]').forEach((root) => {
    const tabs = Array.from(root.querySelectorAll('[role="tab"]'));
    const panels = tabs
      .map((tab) => document.getElementById(tab.getAttribute('aria-controls')))
      .filter(Boolean);

    const activate = (nextTab, focusTab = false) => {
      tabs.forEach((tab) => {
        const active = tab === nextTab;
        tab.setAttribute('aria-selected', String(active));
        tab.tabIndex = active ? 0 : -1;
      });
      panels.forEach((panel) => {
        const inactive = panel.id !== nextTab.getAttribute('aria-controls');
        panel.toggleAttribute('data-inactive', inactive);
        panel.hidden = inactive;
      });
      if (focusTab) nextTab.focus({ preventScroll: true });
    };

    tabs.forEach((tab, index) => {
      tab.addEventListener('click', () => activate(tab, false));
      tab.addEventListener('keydown', (event) => {
        if (event.key === 'ArrowRight') {
          event.preventDefault();
          activate(tabs[(index + 1) % tabs.length], true);
        } else if (event.key === 'ArrowLeft') {
          event.preventDefault();
          activate(tabs[(index - 1 + tabs.length) % tabs.length], true);
        } else if (event.key === 'Home') {
          event.preventDefault();
          activate(tabs[0], true);
        } else if (event.key === 'End') {
          event.preventDefault();
          activate(tabs[tabs.length - 1], true);
        }
      });
    });

    const initial = tabs.find((t) => t.getAttribute('aria-selected') === 'true') || tabs[0];
    if (initial) activate(initial, false);
  });

  /* Silent inline copy buttons (no celebratory toast) */
  document.querySelectorAll('[data-copy-target]').forEach((btn) => {
    let resetTimer = null;
    const defaultLabel = btn.textContent;
    const copiedLabel = btn.getAttribute('data-copied-label') || 'Copied';

    btn.addEventListener('click', async () => {
      const target = document.getElementById(btn.getAttribute('data-copy-target'));
      if (!target) return;
      const text = target.textContent.trim();
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = copiedLabel;
        clearTimeout(resetTimer);
        resetTimer = setTimeout(() => {
          btn.textContent = defaultLabel;
        }, 1800);
      } catch {
        /* Fallback selection if clipboard API is unavailable */
        const range = document.createRange();
        range.selectNodeContents(target);
        const sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      }
    });
  });

  /* Close mobile details menu when navigating to an anchor */
  document.querySelectorAll('.nav-mobile a').forEach((link) => {
    link.addEventListener('click', () => {
      const details = link.closest('details');
      if (details) details.open = false;
    });
  });
})();
