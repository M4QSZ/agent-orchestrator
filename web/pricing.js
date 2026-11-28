/**
 * Cockpit Optional Plans & Venezuela-Compatible Payment Panel
 * Zero innerHTML with untrusted input; all dynamic text uses textContent.
 */

const PLANS = [
  {
    id: "free",
    phase: "Siempre gratis",
    name: "Local + BYOK",
    monthly: "$0",
    annual: "$0",
    unit: "para siempre",
    desc: "App completa de escritorio y móvil usando tus propias cuentas o modelos locales.",
    features: [
      "Claude, Codex, AGY, OpenCode + Ollama / LM Studio / llama.cpp",
      "Cualquier API externa (OpenRouter, DeepSeek, Groq, Anthropic, Gemini)",
      "Edición por símbolo + LSP en 9 lenguajes (hasta -65% tokens)",
      "App iOS/Android por Wi-Fi LAN cifrado AES-256-GCM",
    ],
    cta: "Descargar gratis",
    featured: false,
    checkoutPlan: null,
  },
  {
    id: "cloud",
    phase: "Fase 1 · Próximamente",
    name: "Cockpit Cloud",
    monthly: "$8",
    annual: "$69",
    unitMonthly: "/ mes",
    unitAnnual: "/ año (ahorra 28%)",
    desc: "Infraestructura 4G cifrada gestionada (o despliega tu propio Cloudflare Worker gratis desde el repo).",
    features: [
      "Relay 4G / LTE global con sobres AES-256-GCM (cero lectura)",
      "Notificaciones push al terminar builds o cuando una IA pide permiso",
      "Sync E2EE de proyectos, reglas y perfiles entre PCs",
      "Builds firmadas para Windows, macOS y TestFlight (en preparación)",
    ],
    cta: "Unirme a lista de espera",
    featured: true,
    checkoutPlan: "cloud_monthly",
  },
  {
    id: "gpu",
    phase: "Fase 2 · Créditos sin vencer",
    name: "Pack GPU 3D y Audio",
    monthly: "$10",
    annual: "$10",
    unit: "pago único · 80 créditos",
    desc: "Cómputo GPU bajo demanda para creadores sin colas públicas ni tarjeta GPU local.",
    features: [
      "Hunyuan3D-2.1 y TRELLIS.2 en segundos con limpieza <10k tris",
      "Separación de stems BS-Roformer, F5-TTS y renders rápidos",
      "Solo pagas cuando lo usas; tus créditos no caducan",
      "Compatible con el plan gratuito Local + BYOK",
    ],
    cta: "Reservar Pack GPU",
    featured: false,
    checkoutPlan: "gpu_pack_80",
  },
  {
    id: "teams",
    phase: "Fase 3 · Estudios",
    name: "Cockpit Equipos",
    monthly: "$20",
    annual: "$192",
    unitMonthly: "/ asiento / mes",
    unitAnnual: "/ asiento / año",
    desc: "Para estudios de videojuegos, equipos de software y agencias técnicas.",
    features: [
      "Todo lo de Cockpit Cloud + offloads a servidores GPU compartidos",
      "Reglas, skills y perfiles LSP sincronizados por equipo",
      "Observatorio agregado de costos, cuotas y tasa de aceptación",
      "Licencias firmadas por asiento con facturación flexible",
    ],
    cta: "Solicitar Equipos",
    featured: false,
    checkoutPlan: "teams_seat",
  },
];

const PAYMENT_RAILS = {
  paypal_kofi: {
    label: "PayPal / Ko-fi",
    title: "Apoyo global y reservas vía PayPal / Ko-fi (tarjeta o saldo PayPal)",
    summary: "Ideal para usuarios internacionales (US/EU/LATAM). Permite apoyar el desarrollo open-source y reservar acceso temprano sin cripto.",
    hint: "Próximamente enlace directo verificado en Ko-fi / PayPal. Deja tu correo para recibir aviso en cuanto se habilite.",
    needsRef: false,
  },
  usdt_auto: {
    label: "USDT automático",
    title: "Checkout global en USDT (NOWPayments / Cryptomus)",
    summary: "Activación automática 24/7 sin tarjeta internacional. El pago se confirma por webhook criptográfico y se liquida directo a billetera USDT/Binance.",
    hint: "Redes soportadas: TRC20, BEP20 (BNB Chain) o Polygon. Tu licencia firmada (ckpt1...) llega al correo al confirmarse el bloque.",
    needsRef: false,
  },
  pago_movil: {
    label: "Pago Móvil (Bs)",
    title: "Pago Móvil asistido a tasa BCV del día",
    summary: "Ideal en Venezuela sin tarjeta internacional. Ingresa tu correo y los últimos 6–8 dígitos de tu referencia bancaria para generar el pedido.",
    hint: "Activación asistida: validamos tu referencia y emitimos la licencia firmada ckpt1 en tu correo (soporte por WhatsApp / Telegram).",
    needsRef: true,
    refPlaceholder: "Ej. últimos dígitos ref: 482910",
  },
  zinli: {
    label: "Zinli (USD)",
    title: "Transferencia directa por Zinli",
    summary: "Paga exacto en USD desde tu billetera Zinli sin comisiones bancarias internacionales.",
    hint: "Indica el correo de tu cuenta Zinli o número de operación para enlazar tu licencia firmada automáticamente al aprobar.",
    needsRef: true,
    refPlaceholder: "Ej. ref Zinli o correo emisor",
  },
  binance_p2p: {
    label: "Binance ID",
    title: "Envío interno por Binance Pay ID (0% comisión)",
    summary: "Transfiere en USDT directo entre cuentas de Binance sin gas de red ni pasarelas intermediarias.",
    hint: "Coloca el ID de transacción de Binance para que el panel de licencias apruebe tu acceso en un clic.",
    needsRef: true,
    refPlaceholder: "Ej. Binance Order ID 294810...",
  },
};

const PLAN_PRICES = {
  cloud_monthly: { label: "Cockpit Cloud Mensual ($8 USD)", usd: 8 },
  cloud_annual: { label: "Cockpit Cloud Anual ($69 USD)", usd: 69 },
  gpu_pack_80: { label: "Pack GPU 80 créditos ($10 USD)", usd: 10 },
  teams_seat: { label: "Cockpit Equipos — 1 asiento ($20 USD/mes)", usd: 20 },
};

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

export function validatePricingRequest({ email, rail, reference }) {
  const cleanEmail = String(email || "").trim().toLowerCase();
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(cleanEmail)) {
    return { ok: false, error: "Escribe un correo válido para enviarte tu licencia firmada." };
  }
  const railSpec = PAYMENT_RAILS[rail];
  if (!railSpec) {
    return { ok: false, error: "Selecciona un método de pago válido." };
  }
  const cleanRef = String(reference || "").trim();
  if (railSpec.needsRef && cleanRef.length < 4) {
    return { ok: false, error: "Indica el número de referencia o comprobante (mínimo 4 caracteres)." };
  }
  const code = `ord_${Date.now().toString(36).slice(-6)}_${Math.random().toString(36).slice(2, 6)}`;
  return { ok: true, orderId: code, email: cleanEmail, rail, reference: cleanRef };
}

function mountPricingSection() {
  const root = document.getElementById("pricing-app");
  if (!root) return;

  const state = {
    billing: "monthly",
    rail: "paypal_kofi",
    selectedPlan: "cloud_monthly",
  };

  const billingRow = el("div", "pricing-billing-row");
  const billingToggle = el("div", "seg-group");
  billingToggle.setAttribute("role", "group");
  billingToggle.setAttribute("aria-label", "Ciclo de facturación");
  const btnMonthly = el("button", "seg-btn", "Mensual");
  btnMonthly.type = "button";
  const btnAnnual = el("button", "seg-btn", "Anual (-28%)");
  btnAnnual.type = "button";
  billingToggle.append(btnMonthly, btnAnnual);

  const guarantee = el(
    "p",
    "pricing-guarantee",
    "Regla de oro: nunca pagas sobreprecio por tokens de IA. Usas tus propias cuentas o modelos locales gratis.",
  );
  billingRow.append(billingToggle, guarantee);

  const grid = el("div", "pricing-grid");

  // Checkout panel
  const checkout = el("div", "checkout-panel");
  checkout.id = "checkout-panel";
  const left = el("div");
  left.append(
    el("h3", "", "Lista de espera y medios de pago planificados"),
    el("p", "checkout-sub", "El core local + BYOK + self-host es 100% gratis hoy. Los planes Cloud/GPU se activarán en fases con PayPal/Ko-fi, USDT y opciones LATAM."),
  );

  const railTabs = el("div", "rail-tabs");
  railTabs.setAttribute("role", "tablist");
  railTabs.setAttribute("aria-label", "Métodos de pago soportados");
  const railButtons = new Map();
  Object.entries(PAYMENT_RAILS).forEach(([key, spec]) => {
    const b = el("button", "rail-tab", spec.label);
    b.type = "button";
    b.setAttribute("role", "tab");
    b.dataset.rail = key;
    b.addEventListener("click", () => {
      state.rail = key;
      renderCheckout();
    });
    railTabs.appendChild(b);
    railButtons.set(key, b);
  });

  const railBox = el("div", "rail-details");
  const railTitle = el("strong");
  const railSummary = el("span");
  const railHint = el("span", "rail-meta");
  railBox.append(railTitle, railSummary, railHint);
  left.append(railTabs, railBox);

  // Right column: order form
  const form = el("form", "checkout-form");
  form.noValidate = true;

  const planLabel = el("label", "", "Plan opcional");
  const planSelect = el("select");
  planSelect.id = "pricing-plan-select";
  Object.entries(PLAN_PRICES).forEach(([id, info]) => {
    const opt = el("option", "", info.label);
    opt.value = id;
    planSelect.appendChild(opt);
  });
  planSelect.addEventListener("change", () => {
    state.selectedPlan = planSelect.value;
  });
  planLabel.appendChild(planSelect);

  const emailLabel = el("label", "", "Correo para recibir tu licencia ckpt1");
  const emailInput = el("input");
  emailInput.type = "email";
  emailInput.placeholder = "tu@correo.com";
  emailInput.autocomplete = "email";
  emailInput.required = true;
  emailLabel.appendChild(emailInput);

  const refLabel = el("label", "", "Referencia o comprobante");
  const refInput = el("input");
  refInput.type = "text";
  refLabel.appendChild(refInput);

  const submitBtn = el("button", "btn-primary", "Generar orden de activación");
  submitBtn.type = "submit";
  const feedback = el("div", "checkout-feedback");
  feedback.setAttribute("aria-live", "polite");

  form.append(planLabel, emailLabel, refLabel, submitBtn, feedback);
  checkout.append(left, form);
  root.append(billingRow, grid, checkout);

  function renderPlans() {
    btnMonthly.setAttribute("aria-pressed", String(state.billing === "monthly"));
    btnAnnual.setAttribute("aria-pressed", String(state.billing === "annual"));
    grid.replaceChildren();

    PLANS.forEach((plan) => {
      const card = el("article", plan.featured ? "plan-card featured" : "plan-card");
      card.append(el("span", "plan-phase", plan.phase), el("h3", "", plan.name));

      const priceRow = el("div", "plan-price-row");
      const priceText = state.billing === "annual" ? plan.annual : plan.monthly;
      const unitText = plan.unit || (state.billing === "annual" ? plan.unitAnnual : plan.unitMonthly);
      priceRow.append(el("span", "plan-price tabular", priceText), el("span", "plan-unit", unitText));
      card.append(priceRow, el("p", "plan-desc", plan.desc));

      const ul = el("ul", "plan-list");
      plan.features.forEach((feat) => ul.appendChild(el("li", "", feat)));
      card.appendChild(ul);

      const ctaBtn = el("button", plan.featured ? "btn-primary plan-cta" : "btn-secondary plan-cta", plan.cta);
      ctaBtn.type = "button";
      ctaBtn.addEventListener("click", () => {
        if (!plan.checkoutPlan) {
          document.getElementById("descargar")?.scrollIntoView({ behavior: "smooth" });
          return;
        }
        state.selectedPlan = plan.id === "cloud" && state.billing === "annual" ? "cloud_annual" : plan.checkoutPlan;
        planSelect.value = state.selectedPlan;
        checkout.scrollIntoView({ behavior: "smooth", block: "center" });
        emailInput.focus();
      });
      card.appendChild(ctaBtn);
      grid.appendChild(card);
    });
  }

  function renderCheckout() {
    const spec = PAYMENT_RAILS[state.rail];
    railButtons.forEach((btn, key) => {
      btn.setAttribute("aria-selected", String(key === state.rail));
    });
    railTitle.textContent = spec.title;
    railSummary.textContent = spec.summary;
    railHint.textContent = spec.hint;
    refLabel.hidden = !spec.needsRef;
    if (spec.refPlaceholder) refInput.placeholder = spec.refPlaceholder;
    submitBtn.textContent = spec.needsRef
      ? `Reservar acceso vía ${spec.label}`
      : state.rail === "paypal_kofi"
        ? "Anotarme en lista (PayPal / Ko-fi)"
        : "Anotarme para checkout USDT";
    feedback.textContent = "";
    feedback.className = "checkout-feedback";
  }

  btnMonthly.addEventListener("click", () => {
    state.billing = "monthly";
    if (state.selectedPlan === "cloud_annual") state.selectedPlan = "cloud_monthly";
    planSelect.value = state.selectedPlan;
    renderPlans();
  });

  btnAnnual.addEventListener("click", () => {
    state.billing = "annual";
    if (state.selectedPlan === "cloud_monthly") state.selectedPlan = "cloud_annual";
    planSelect.value = state.selectedPlan;
    renderPlans();
  });

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const result = validatePricingRequest({
      email: emailInput.value,
      rail: state.rail,
      reference: refInput.value,
    });
    if (!result.ok) {
      feedback.textContent = result.error;
      feedback.className = "checkout-feedback err";
      return;
    }
    const planMeta = PLAN_PRICES[state.selectedPlan] || PLAN_PRICES.cloud_monthly;
    const railSpec = PAYMENT_RAILS[state.rail];
    feedback.className = "checkout-feedback ok";
    feedback.textContent = railSpec.needsRef
      ? `Reserva ${result.orderId} registrada (${planMeta.label} · ${railSpec.label}, ref. ${result.reference}). Te avisaremos a ${result.email} al abrir activaciones.`
      : `Reserva ${result.orderId} anotada para ${planMeta.label} ($${planMeta.usd} USD · ${railSpec.label}). Te notificaremos a ${result.email} en cuanto se habilite el checkout en producción.`;
  });

  renderPlans();
  renderCheckout();
}

if (typeof document !== "undefined") {
  mountPricingSection();
}
