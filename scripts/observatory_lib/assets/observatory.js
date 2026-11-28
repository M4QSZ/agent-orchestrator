(() => {
  // 1. Pestañas accesibles con hidden="until-found", sincronización beforematch y teclado.
  const tablist = document.querySelector('.tablist');
  const tabs = [...tablist.querySelectorAll('[role="tab"]')];
  const panels = tabs.map((t) => document.getElementById(t.id.replace('tab-', 'panel-')));

  function selectTab(selected, focusIt = false, scrollTab = true) {
    tabs.forEach((tab, idx) => {
      const active = tab === selected;
      tab.setAttribute('aria-selected', active ? 'true' : 'false');
      tab.toggleAttribute('focusgroupstart', active);
      if (!('focusGroup' in HTMLElement.prototype)) {
        tab.tabIndex = active ? 0 : -1;
      }
      const panel = panels[idx];
      if (active) {
        panel.hidden = false;
        panel.tabIndex = 0;
      } else {
        panel.hidden = 'until-found';
        panel.removeAttribute('tabindex');
      }
    });
    if (scrollTab) {
      try {
        selected.scrollIntoView({ block: 'nearest', inline: 'nearest', container: 'nearest' });
      } catch (_) {
        const left = selected.offsetLeft - tablist.clientWidth / 2 + selected.clientWidth / 2;
        tablist.scrollTo({ left: Math.max(0, left), behavior: 'auto' });
      }
    }
    if (focusIt) selected.focus();
  }

  tabs.forEach((tab, idx) => {
    tab.addEventListener('click', () => selectTab(tab, false, true));
    tab.addEventListener('keydown', (e) => {
      let next = null;
      if (e.key === 'ArrowRight') next = tabs[(idx + 1) % tabs.length];
      else if (e.key === 'ArrowLeft') next = tabs[(idx - 1 + tabs.length) % tabs.length];
      else if (e.key === 'Home') next = tabs[0];
      else if (e.key === 'End') next = tabs[tabs.length - 1];
      if (next) {
        e.preventDefault();
        selectTab(next, true, true);
      }
    });
    panels[idx].addEventListener('beforematch', () => selectTab(tab, false, true));
  });
  selectTab(tabs[0], false, false);

  // 2. Tablas ordenables mediante Invoker Commands y fallback por clic.
  const collator = new Intl.Collator('es', { numeric: true, sensitivity: 'base' });
  const statusEl = document.getElementById('sort-status');

  function reorderRows(tbody, ordered) {
    for (const row of ordered) {
      if (typeof tbody.moveBefore === 'function') tbody.moveBefore(row, null);
      else tbody.appendChild(row);
    }
  }

  function wireSortableTable(table) {
    const tbody = table.tBodies[0];
    if (!tbody) return;

    function sortBy(button) {
      const th = button.closest('th');
      if (!th) return;
      const dir = th.getAttribute('aria-sort') === 'ascending' ? 'descending' : 'ascending';
      for (const h of table.tHead.rows[0].cells) h.removeAttribute('aria-sort');
      th.setAttribute('aria-sort', dir);

      const colIdx = th.cellIndex;
      const type = th.dataset.type || 'text';
      const factor = dir === 'ascending' ? 1 : -1;
      const rows = [...tbody.rows];
      const keyed = rows.map((row) => {
        const cell = row.cells[colIdx];
        const raw = cell?.dataset.value ?? cell?.textContent.trim() ?? '';
        return { row, val: type === 'number' ? Number(raw) : raw };
      });
      keyed.sort((a, b) =>
        factor * (type === 'number' ? (a.val - b.val) : collator.compare(a.val, b.val))
      );
      const ordered = keyed.map((k) => k.row);
      if (typeof table.startViewTransition === 'function') {
        table.startViewTransition(() => reorderRows(tbody, ordered));
      } else {
        reorderRows(tbody, ordered);
      }
      const dirEs = dir === 'ascending' ? 'ascendente' : 'descendente';
      statusEl.textContent = `Ordenado por ${button.textContent.trim()}, ${dirEs}, ${ordered.length} filas`;
    }

    table.addEventListener('command', (ev) => {
      if (ev.command === '--sort' && ev.source) sortBy(ev.source);
    });

    if (!('commandForElement' in HTMLButtonElement.prototype)) {
      for (const btn of table.tHead.querySelectorAll('button[command="--sort"]')) {
        btn.addEventListener('click', () => sortBy(btn));
      }
    }
  }

  for (const tbl of document.querySelectorAll('table[id$="-table"]')) {
    if (tbl.tHead?.querySelector('button[command="--sort"]')) {
      wireSortableTable(tbl);
    }
  }
})();
