const sessionMetrics = (() => {
  const panel = $("rightPanelDlg");
  const numbers = new Intl.NumberFormat(document.documentElement.lang, {maximumFractionDigits: 1});
  const valid = value => Number.isFinite(value) && value >= 0;
  let timer, request;

  function renderTokens(thread) {
    if (!panel.open) return;
    updateText("rpStatusMeta", $("sub").textContent || tr("Conectado", "Connected"));
    const sums = thread?.token_usage || {};
    const format = value => valid(value) ? numbers.format(value) : "—";
    updateText("tokenTotal", format(sums.total));
    updateText("tokenInput", format(sums.input));
    updateText("tokenOutput", format(sums.output));
    updateText("tokenCache", format(sums.cache));
  }

  function percentage(id, value) {
    const pct = valid(value) ? Math.min(100, value) : null;
    updateText(id, pct === null ? "—" : numbers.format(pct) + "%");
    const track = $(id).previousElementSibling;
    track.style.setProperty("--pct", (pct ?? 0) + "%");
    track.style.setProperty("--load-color", pct >= 90 ? "var(--red)" : pct >= 75 ? "var(--amb)" : "var(--pri)");
    $(id).closest("dl > div").hidden = pct === null;
  }

  function space(used, free) {
    const parts = [];
    if (valid(used)) parts.push(numbers.format(used) + tr(" GiB en uso", " GiB used"));
    if (valid(free)) parts.push(numbers.format(free) + tr(" GiB libres", " GiB free"));
    return parts.join(" · ");
  }

  function renderPerformance(data, status) {
    updateText("perfStatus", status);
    percentage("pcCpu", data?.cpu_pct);
    percentage("pcGpu", data?.gpu_pct);
    percentage("pcRam", data?.ram_used_pct);
    percentage("pcDisk", data?.disk_used_pct);
    updateText("ramSpace", space(data?.ram_used_gb, data?.ram_free_gb));
    updateText("diskSpace", space(null, data?.disk_free_gb));
  }

  function visible() {
    return panel.open && !document.hidden && isPaired && token;
  }

  async function refresh() {
    if (!visible() || request) return;
    const controller = new AbortController();
    request = controller;
    const timeout = setTimeout(() => controller.abort(), 10000);
    const result = await api("/v1/performance", null, false, controller.signal).catch(() => null);
    clearTimeout(timeout);
    if (request !== controller) return;
    request = null;
    if (!visible()) return;
    const data = result?.ok ? result.data : null;
    const available = data && [
      data.cpu_pct, data.gpu_pct, data.ram_used_pct, data.ram_used_gb,
      data.ram_free_gb, data.disk_used_pct, data.disk_free_gb
    ].some(valid);
    renderPerformance(data, available ? "" : tr("No disponible", "Unavailable"));
    timer = setTimeout(refresh, available ? 2000 : 15000);
  }

  function sync() {
    clearTimeout(timer);
    request?.abort();
    request = null;
    if (visible()) {
      renderPerformance(null, tr("Cargando…", "Loading…"));
      refresh();
    }
  }

  panel.addEventListener("close", () => {
    if (panel.open) return;
    sync();
    if (pendingToast) {
      const toast = pendingToast;
      pendingToast = null;
      showToast(toast.msg, toast.tone);
    }
  });
  document.addEventListener("visibilitychange", sync);
  return {renderTokens, sync};
})();
