/**
 * Cockpit 5-Tier Plans (Local+BYOK, Cloud, Pro Voice+Creator, Teams, Top-Ups)
 * & Global + LATAM Payment Rails (`ckpt2` Ed25519 License Keys).
 * Zero innerHTML with untrusted input; all dynamic text uses textContent.
 */

export const PLANS = [
  {
    id: "free",
    phase: "Siempre gratis",
    name: "Local + BYOK",
    monthly: "$0",
    annual: "$0",
    unit: "para siempre",
    desc: "App completa de escritorio y móvil usando tus propias cuentas, modelos locales o tu propia clave API.",
    features: [
      "Claude, Codex, AGY, OpenCode + Ollama / LM Studio / llama.cpp",
      "Herramientas MCP $0 (edición por símbolo, LSP 9 lenguajes, memoria híbrida)",
      "App iOS/Android por Wi-Fi LAN cifrado AES-256-GCM + Cloudflare Relay en tu propio servidor",
      "Voz en Vivo BYOK ilimitada usando tu propia GEMINI_API_KEY",
    ],
    cta: "Descargar gratis",
    featured: false,
    checkoutMonthly: null,
    checkoutAnnual: null,
  },
  {
    id: "cloud",
    phase: "Infraestructura gestionada",
    name: "Cockpit Cloud",
    monthly: "$8",
    annual: "$69",
    unitMonthly: "/ mes",
    unitAnnual: "/ año (ahorra 28%)",
    desc: "Relay 4G cifrado listo en 1 clic, alertas push y Voz en Vivo gestionada para empezar sin configurar claves.",
    features: [
      "60 min/mes de Voz en Vivo gestionada (tope justo 25 min/día)",
      "Relay 4G / LTE E2EE gestionado (15k req/día · 250 MB/día · 3 equipos)",
      "Alertas push (100/día), webhook WhatsApp 24/7 (500/día) y preparación de archivos para Canva (30/día)",
      "Activación 1-clic con clave Ed25519 (ckpt2) sin configurar servidores",
    ],
    cta: "Elegir Cloud",
    featured: false,
    checkoutMonthly: "cloud_monthly",
    checkoutAnnual: "cloud_yearly",
  },
  {
    id: "pro",
    phase: "Más popular · Voz + 4G Pro",
    name: "Cockpit Pro",
    monthly: "$19",
    annual: "$169",
    unitMonthly: "/ mes",
    unitAnnual: "/ año (ahorra 26%)",
    desc: "Para programar manos libres cada día y operar tu móvil, WhatsApp y Canva 4G con amplia cuota garantizada.",
    features: [
      "250 min/mes de Voz en Vivo gestionada (tope justo 60 min/día · renovación fluida)",
      "Relay 4G / LTE prioritario E2EE (50k req/día · 1 GB/día · 3 equipos)",
      "Alertas push (500/día), webhook WhatsApp 24/7 (2,000/día) y preparación de archivos para Canva (150/día)",
      "Soporte prioritario + acceso anticipado a funciones Pro",
    ],
    cta: "Elegir Pro",
    featured: true,
    checkoutMonthly: "pro_monthly",
    checkoutAnnual: "pro_yearly",
  },
  {
    id: "teams",
    phase: "Estudios y Equipos",
    name: "Cockpit Teams",
    monthly: "$29",
    annual: "$279",
    unitMonthly: "/ asiento / mes",
    unitAnnual: "/ asiento / año (-20%)",
    desc: "Para estudios Roblox/3D, equipos de ingeniería y agencias con alta capacidad 4G y múltiples equipos.",
    features: [
      "400 min/mes por asiento de Voz en Vivo gestionada (tope 100 min/día)",
      "Relay 4G Studio E2EE (150k req/día · 3 GB/día · hasta 5 equipos/asiento)",
      "Alertas push (1,500/día), webhook WhatsApp (5,000/día) y preparación de archivos para Canva (500/día)",
      "Gestión de licencias por asiento (ckpt2) y sincronización de habilidades y reglas",
    ],
    cta: "Elegir Teams",
    featured: false,
    checkoutMonthly: "teams_monthly",
    checkoutAnnual: "teams_yearly",
  },
  {
    id: "topup",
    phase: "Sin suscripción · No caduca",
    name: "Voice Top-Up",
    monthly: "$10",
    annual: "$10",
    unit: "pago único",
    desc: "Recarga acumulable de Voz en Vivo compatible con cualquier plan, incluido Local + BYOK gratis.",
    features: [
      "+150 minutos de Voz en Vivo gestionada (nunca caducan)",
      "Tope justo de 45 min/día · tokens efímeros seguros sin clave de API",
      "Se acreditan directo a tu clave Ed25519 (ckpt2) al confirmarse",
      "Solo Voz en Vivo (para Relay 4G gestionado elige Cloud, Pro o Teams)",
    ],
    cta: "Comprar +150 min",
    featured: false,
    checkoutMonthly: "topup_voice_150",
    checkoutAnnual: "topup_voice_150",
  },
];

export const PAYMENT_RAILS = {
  paypal_kofi: {
    label: "PayPal",
    title: "Pago instantáneo con PayPal (Saldo PayPal o tarjeta)",
    summary: "Paga en USD con tu cuenta PayPal. Confirmación automática por PayPal IPN y emisión instantánea de tu clave firmada ckpt2.",
    hint: "Al completar el pago en PayPal regresarás aquí con tu licencia Ed25519 (ckpt2...) lista para copiar.",
    needsRef: false,
    liveCheckout: "paypal",
  },
  usdt_auto: {
    label: "USDT automático",
    title: "Pago instantáneo en USDT o criptomonedas (NOWPayments)",
    summary: "Activación automática 24/7 sin tarjeta internacional. Genera factura en vivo con confirmación criptográfica IPN y entrega de clave ckpt2.",
    hint: "Redes soportadas: USDT BEP20 (BSC), TRC20, Polygon y más. Al confirmarse el bloque, tu licencia ckpt2 queda lista aquí.",
    needsRef: false,
    liveCheckout: "nowpayments",
  },
  binance_p2p: {
    label: "Binance Pay ID",
    title: "Envío interno por Binance Pay ID: 775700028 (Alias: MQSZ · 0% comisión)",
    summary: "Envía el monto exacto en USDT desde tu app de Binance usando Binance ID 775700028 (Alias: MQSZ) sin gas de red.",
    hint: "Luego pega aquí el ID de orden de Binance para aprobar y emitir tu clave ckpt2 en 1 clic.",
    needsRef: true,
    refPlaceholder: "Ej. número de orden de Binance 294810...",
  },
};

export const PLAN_PRICES = {
  cloud_monthly: { label: "Cockpit Cloud Mensual ($8 USD · Relay 4G + 60 min voz)", labelEn: "Cockpit Cloud Monthly ($8 USD · 4G Relay + 60 voice min)", usd: 8 },
  cloud_yearly: { label: "Cockpit Cloud Anual ($69 USD · ahorra 28%)", labelEn: "Cockpit Cloud Yearly ($69 USD · save 28%)", usd: 69 },
  pro_monthly: { label: "Cockpit Pro Mensual ($19 USD · Relay 4G Pro + 250 min voz)", labelEn: "Cockpit Pro Monthly ($19 USD · Pro 4G Relay + 250 voice min)", usd: 19 },
  pro_yearly: { label: "Cockpit Pro Anual ($169 USD · ahorra 26%)", labelEn: "Cockpit Pro Yearly ($169 USD · save 26%)", usd: 169 },
  teams_monthly: { label: "Cockpit Teams Mensual ($29 USD/asiento · 400 min voz)", labelEn: "Cockpit Teams Monthly ($29 USD/seat · 400 voice min)", usd: 29 },
  teams_yearly: { label: "Cockpit Teams Anual ($279 USD/asiento · -20%)", labelEn: "Cockpit Teams Yearly ($279 USD/seat · -20%)", usd: 279 },
  topup_voice_150: { label: "Voice Top-Up +150 min Voz en Vivo ($10 USD · no caduca)", labelEn: "Voice Top-Up +150 Live Voice min ($10 USD · never expires)", usd: 10 },
};

const EN_PLANS = {
  free: {
    phase: "Always free",
    unit: "forever",
    desc: "Full native desktop & mobile apps using your own subscriptions, local models or your own API key.",
    features: [
      "Claude, Codex, AGY, OpenCode + Ollama / LM Studio / llama.cpp",
      "$0 MCP tools (symbol editing, 9-language LSP, hybrid memory)",
      "iOS/Android app over AES-256-GCM LAN Wi-Fi + self-host Cloudflare Relay",
      "Unlimited BYOK Live Voice using your own GEMINI_API_KEY",
    ],
    cta: "Download free",
  },
  cloud: {
    phase: "Managed infrastructure",
    unitMonthly: "/ mo",
    unitAnnual: "/ yr (save 28%)",
    desc: "One-click encrypted 4G relay, push alerts & managed Live Voice with zero key setup.",
    features: [
      "60 min/mo managed Live Voice (25 min/day fair-use cap)",
      "Managed 4G / LTE E2EE relay (15k req/day · 250 MB/day · 3 devices)",
      "Push alerts (100/day), 24/7 WhatsApp webhook (500/day) & Canva staging (30/day)",
      "Activate with a signed Ed25519 key (ckpt2) in one click, without server setup",
    ],
    cta: "Choose Cloud",
  },
  pro: {
    phase: "Most popular · Voice + 4G Pro",
    unitMonthly: "/ mo",
    unitAnnual: "/ yr (save 26%)",
    desc: "For daily hands-free coding and high-capacity 4G mobile, WhatsApp & Canva automation.",
    features: [
      "250 min/mo managed Live Voice (60 min/day fair-use cap · seamless renew)",
      "Priority 4G / LTE E2EE relay (50k req/day · 1 GB/day · 3 devices)",
      "Push alerts (500/day), 24/7 WA webhook (2,000/day) & Canva staging (150/day)",
      "Priority support + early access to Pro features",
    ],
    cta: "Choose Pro",
  },
  teams: {
    phase: "Studios & Teams",
    unitMonthly: "/ seat / mo",
    unitAnnual: "/ seat / yr (-20%)",
    desc: "For Roblox/3D studios, engineering teams & agencies with multi-device 4G capacity.",
    features: [
      "400 min/seat/mo managed Live Voice (100 min/day fair-use cap)",
      "Studio 4G E2EE relay (150k req/day · 3 GB/day · up to 5 devices/seat)",
      "Push alerts (1,500/day), 24/7 WA webhook (5,000/day) & Canva staging (500/day)",
      "Seat license management (ckpt2) & team-synced skills/rules",
    ],
    cta: "Choose Teams",
  },
  topup: {
    phase: "No subscription · Never expires",
    unit: "one-time",
    desc: "Stackable Live Voice top-up compatible with any plan, including free Local + BYOK.",
    features: [
      "+150 managed Live Voice minutes (never expire)",
      "45 min/day fair-use cap · secure ephemeral tokens, no API key needed",
      "Credited directly to your signed Ed25519 key (ckpt2)",
      "Voice only (choose Cloud, Pro or Teams for Managed 4G Relay)",
    ],
    cta: "Buy +150 min",
  },
};

const EN_RAILS = {
  paypal_kofi: {
    label: "PayPal",
    title: "Instant checkout via PayPal (PayPal balance or card)",
    summary: "Pay in USD with your PayPal account. Verified automatically via PayPal IPN with instant ckpt2 license delivery.",
    hint: "After completing checkout on PayPal, you return here with your signed Ed25519 key (ckpt2...) ready to copy.",
  },
  usdt_auto: {
    label: "Instant USDT",
    title: "Instant USDT / Crypto checkout (NOWPayments)",
    summary: "24/7 automatic activation without an international card. Live invoice with cryptographic IPN verification and ckpt2 delivery.",
    hint: "Supported networks: USDT BEP20 (BSC), TRC20, Polygon & more. On block confirmation, your ckpt2 key activates here.",
  },
  binance_p2p: {
    label: "Binance Pay ID",
    title: "Internal Binance Pay ID: 775700028 (Alias: MQSZ · 0% fee)",
    summary: "Send the exact USD amount in USDT from Binance to Binance ID 775700028 (Alias: MQSZ) with zero network gas.",
    hint: "Paste your Binance Order ID below to verify and issue your ckpt2 key in 1 click.",
    refPlaceholder: "e.g. Binance Order ID 294810...",
  },
};

const PRICING_UI = {
  en: {
    billingAria: "Billing cycle",
    monthly: "Monthly",
    annual: "Yearly (save up to 28%)",
    guarantee: "Golden rule: zero markup on your CLIs or BYOK keys. Signed ckpt2 licenses unlock Managed 4G Relay & Managed Live Voice with transparent fair-use limits.",
    checkoutTitle: "Signed license key (ckpt2) & payment rails",
    checkoutSub: "Local + BYOK core is 100% free today. Activate instantly with PayPal, automatic USDT (NOWPayments), or 0%-fee Binance Pay ID.",
    railsAria: "Supported payment methods",
    planLabel: "Plan or top-up",
    emailLabel: "Email to receive your signed ckpt2 key",
    emailPlaceholder: "you@domain.com",
    refLabel: "Reference or receipt ID",
    submitRef: (l, usd) => `Register order ($${usd} USD) via ${l}`,
    submitPay: (l, usd) => `Pay $${usd} USD with ${l}`,
    submitAuto: (l) => `Continue with ${l}`,
    submitting: "Preparing checkout…",
    redirecting: (l) => `Checkout ready. Opening ${l}…`,
    openCheckoutLink: (l) => `Open ${l} checkout`,
    checkoutCancelled: "Checkout cancelled. You can pick another payment rail or try again.",
    claimPending: "Payment received. Waiting for IPN confirmation…",
    claimReady: "Payment confirmed! Copy your signed ckpt2 license key and paste it in Cockpit:",
    copyKey: "Copy ckpt2 key",
    copiedKey: "Copied!",
    checkAgain: "Check status now",
    serverError: status => `We couldn’t process the request (HTTP ${status}).`,
    unsafeRedirect: "The payment link was blocked because its destination is untrusted.",
    errEmail: "Enter a valid email to receive your ckpt2 license key.",
    errRail: "Select a valid payment method.",
    errRef: "Enter your payment reference or receipt ID (at least 4 characters).",
    okServer: (id, plan, rail, email) => `Registered ${id} (${plan} · ${rail}). Your ckpt2 key will be sent to ${email}.`,
    okManual: (id, plan, rail, ref, email) => `Order ${id} saved (${plan} · ${rail}, ref. ${ref}). We will email your ckpt2 key to ${email}.`,
    okWaitlist: (id, plan, usd, rail, email) => `Reservation ${id} noted for ${plan} ($${usd} USD · ${rail}). We will notify ${email} when activation opens.`,
  },
  es: {
    billingAria: "Ciclo de facturación",
    monthly: "Mensual",
    annual: "Anual (hasta -28%)",
    guarantee: "Regla de oro: nunca pagas sobreprecio por tus CLIs ni claves BYOK. Las licencias ckpt2 desbloquean Relay 4G gestionado y Voz en Vivo con límites justos y transparentes.",
    checkoutTitle: "Activación por clave firmada (ckpt2) y medios de pago",
    checkoutSub: "La versión local con tus propias claves es 100% gratuita. Activa al instante con PayPal, USDT automático (NOWPayments) o Binance Pay ID sin comisión.",
    railsAria: "Métodos de pago soportados",
    planLabel: "Plan o recarga",
    emailLabel: "Correo para recibir tu clave firmada ckpt2",
    emailPlaceholder: "tu@correo.com",
    refLabel: "Referencia o comprobante",
    submitRef: (l, usd) => `Registrar orden ($${usd} USD) vía ${l}`,
    submitPay: (l, usd) => `Pagar $${usd} USD vía ${l}`,
    submitAuto: (l) => `Continuar con ${l}`,
    submitting: "Preparando el pago…",
    redirecting: (l) => `Pago listo. Abriendo ${l}…`,
    openCheckoutLink: (l) => `Abrir el pago en ${l}`,
    checkoutCancelled: "Pago cancelado. Puedes elegir otro método o intentar de nuevo.",
    claimPending: "Pago recibido. Esperando la confirmación por IPN…",
    claimReady: "¡Pago confirmado! Copia tu clave firmada ckpt2 y pégala en Cockpit:",
    copyKey: "Copiar clave ckpt2",
    copiedKey: "¡Copiada!",
    checkAgain: "Verificar ahora",
    serverError: status => `No se pudo procesar la solicitud (HTTP ${status}).`,
    unsafeRedirect: "Se bloqueó el enlace de pago porque el destino no es de confianza.",
    errEmail: "Escribe un correo válido para enviarte tu clave de licencia ckpt2.",
    errRail: "Selecciona un método de pago válido.",
    errRef: "Indica el número de referencia o comprobante (mínimo 4 caracteres).",
    okServer: (id, plan, rail, email) => `Registrado ${id} (${plan} · ${rail}). Recibirás tu clave ckpt2 en ${email}.`,
    okManual: (id, plan, rail, ref, email) => `Reserva ${id} registrada (${plan} · ${rail}, ref. ${ref}). Enviaremos tu clave ckpt2 a ${email}.`,
    okWaitlist: (id, plan, usd, rail, email) => `Reserva ${id} anotada para ${plan} ($${usd} USD · ${rail}). Te avisaremos a ${email} al abrir activaciones.`,
  },
};

function currentLang() {
  if (typeof document !== "undefined") {
    const l = document.documentElement.lang;
    if (l === "es") return "es";
    if (l === "en") return "en";
  }
  return "en";
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

const ALLOWED_CHECKOUT_EXACT_HOSTS = new Set([
  "checkout.stripe.com",
  "billing.stripe.com",
  "paypal.com",
  "www.paypal.com",
  "sandbox.paypal.com",
  "www.sandbox.paypal.com",
  "nowpayments.io",
]);

const ALLOWED_CHECKOUT_SUFFIX_DOMAINS = [
  "lemonsqueezy.com",
  "paddle.com",
  "polar.sh",
  "paypal.com",
  "nowpayments.io",
];

export function isSafeCheckoutUrl(rawUrl, currentOrigin = typeof window !== "undefined" ? window.location.origin : "") {
  try {
    const parsed = new URL(String(rawUrl || "").trim());
    if (parsed.protocol !== "https:" || parsed.username || parsed.password) {
      return false;
    }
    const host = parsed.hostname.toLowerCase();
    if (!host) return false;
    if (currentOrigin) {
      try {
        const cur = new URL(currentOrigin);
        if (cur.protocol === "https:" && parsed.origin === cur.origin) {
          return true;
        }
      } catch {}
    }
    if (ALLOWED_CHECKOUT_EXACT_HOSTS.has(host)) {
      return true;
    }
    return ALLOWED_CHECKOUT_SUFFIX_DOMAINS.some(
      (domain) => host === domain || host.endsWith(`.${domain}`),
    );
  } catch {
    return false;
  }
}

export function validatePricingRequest({ email, rail, reference }) {
  const cleanEmail = String(email || "").trim().toLowerCase();
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(cleanEmail)) {
    return { ok: false, error: PRICING_UI[currentLang()].errEmail };
  }
  const railSpec = PAYMENT_RAILS[rail];
  if (!railSpec) {
    return { ok: false, error: PRICING_UI[currentLang()].errRail };
  }
  const cleanRef = String(reference || "").trim();
  if (railSpec.needsRef && cleanRef.length < 4) {
    return { ok: false, error: PRICING_UI[currentLang()].errRef };
  }
  const code = `ord_${Date.now().toString(36).slice(-6)}_${Math.random().toString(36).slice(2, 6)}`;
  return { ok: true, orderId: code, email: cleanEmail, rail, reference: cleanRef };
}

function swapBillingCycle(planId, toAnnual) {
  const pairs = [
    ["cloud_monthly", "cloud_yearly"],
    ["pro_monthly", "pro_yearly"],
    ["teams_monthly", "teams_yearly"],
  ];
  for (const [m, y] of pairs) {
    if (toAnnual && planId === m) return y;
    if (!toAnnual && planId === y) return m;
  }
  return planId;
}

function mountPricingSection() {
  const root = document.getElementById("pricing-app");
  if (!root) return;

  const state = {
    lang: currentLang(),
    billing: "monthly",
    rail: "paypal_kofi",
    selectedPlan: "pro_monthly",
  };
  const ui = () => PRICING_UI[state.lang] || PRICING_UI.en;
  const railFor = (key) => {
    const base = PAYMENT_RAILS[key];
    return state.lang === "en" ? { ...base, ...(EN_RAILS[key] || {}) } : base;
  };
  const planFor = plan => {
    if (state.lang === "en") return { ...plan, ...EN_PLANS[plan.id] };
    return plan.id === "topup" ? { ...plan, name: "Recarga de voz" } : plan;
  };
  const priceLabelFor = (id) => {
    const info = PLAN_PRICES[id];
    if (state.lang === "en") return info.labelEn;
    return info.label.replace(/^Voice Top-Up /, "Recarga de voz ");
  };

  const billingRow = el("div", "pricing-billing-row");
  const billingToggle = el("div", "seg-group");
  billingToggle.setAttribute("role", "group");
  const btnMonthly = el("button", "seg-btn", "");
  btnMonthly.type = "button";
  const btnAnnual = el("button", "seg-btn", "");
  btnAnnual.type = "button";
  billingToggle.append(btnMonthly, btnAnnual);

  const guarantee = el("p", "pricing-guarantee", "");
  billingRow.append(billingToggle, guarantee);

  const grid = el("div", "pricing-grid");

  // Checkout panel
  const checkout = el("div", "checkout-panel");
  checkout.id = "checkout-panel";
  const left = el("div");
  const checkoutH3 = el("h3", "", "");
  const checkoutSub = el("p", "checkout-sub", "");
  left.append(checkoutH3, checkoutSub);

  const railTabs = el("div", "rail-tabs");
  railTabs.setAttribute("role", "tablist");
  const railButtons = new Map();
  Object.keys(PAYMENT_RAILS).forEach((key) => {
    const b = el("button", "rail-tab", "");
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

  const planLabelText = el("span");
  const planLabel = el("label");
  const planSelect = el("select");
  planSelect.id = "pricing-plan-select";
  planSelect.name = "plan_id";
  const planOptions = new Map();
  Object.keys(PLAN_PRICES).forEach((id) => {
    const opt = el("option", "", "");
    opt.value = id;
    planSelect.appendChild(opt);
    planOptions.set(id, opt);
  });
  planSelect.value = state.selectedPlan;
  planSelect.addEventListener("change", () => {
    state.selectedPlan = planSelect.value;
    renderCheckout();
  });
  planLabel.append(planLabelText, planSelect);

  const emailLabelText = el("span");
  const emailLabel = el("label");
  const emailInput = el("input");
  emailInput.type = "email";
  emailInput.name = "email";
  emailInput.autocomplete = "email";
  emailInput.setAttribute("autocorrect", "off");
  emailInput.setAttribute("autocapitalize", "none");
  emailInput.spellcheck = false;
  emailInput.required = true;
  emailInput.addEventListener("input", () => {
    emailInput.removeAttribute("aria-invalid");
  });
  emailLabel.append(emailLabelText, emailInput);

  const refLabelText = el("span");
  const refLabel = el("label");
  const refInput = el("input");
  refInput.type = "text";
  refInput.name = "reference";
  refInput.setAttribute("autocorrect", "off");
  refInput.setAttribute("autocapitalize", "none");
  refInput.spellcheck = false;
  refInput.addEventListener("input", () => {
    refInput.removeAttribute("aria-invalid");
  });
  refLabel.append(refLabelText, refInput);

  const submitBtn = el("button", "btn-primary", "");
  submitBtn.type = "submit";
  const feedback = el("div", "checkout-feedback");
  feedback.setAttribute("aria-live", "polite");

  form.append(planLabel, emailLabel, refLabel, submitBtn, feedback);
  checkout.append(left, form);
  root.append(billingRow, grid, checkout);

  function renderStaticCopy() {
    const t = ui();
    billingToggle.setAttribute("aria-label", t.billingAria);
    btnMonthly.textContent = t.monthly;
    btnAnnual.textContent = t.annual;
    guarantee.textContent = t.guarantee;
    checkoutH3.textContent = t.checkoutTitle;
    checkoutSub.textContent = t.checkoutSub;
    railTabs.setAttribute("aria-label", t.railsAria);
    railButtons.forEach((btn, key) => {
      btn.textContent = railFor(key).label;
    });
    planOptions.forEach((opt, id) => {
      opt.textContent = priceLabelFor(id);
    });
    planLabelText.textContent = t.planLabel;
    emailLabelText.textContent = t.emailLabel;
    emailInput.placeholder = t.emailPlaceholder;
    refLabelText.textContent = t.refLabel;
  }

  function renderPlans() {
    btnMonthly.setAttribute("aria-pressed", String(state.billing === "monthly"));
    btnAnnual.setAttribute("aria-pressed", String(state.billing === "annual"));
    grid.replaceChildren();

    PLANS.forEach((rawPlan) => {
      const plan = planFor(rawPlan);
      const cls = ["plan-card"];
      if (plan.featured) cls.push("featured");
      if (plan.id === "topup") cls.push("addon");
      const card = el("article", cls.join(" "));
      if (plan.id === "topup") {
        const head = el("div", "addon-head");
        const priceRow = el("div", "plan-price-row");
        priceRow.append(el("span", "plan-price tabular", plan.monthly), el("span", "plan-unit", plan.unit));
        head.append(el("span", "plan-phase", plan.phase), el("h3", "", plan.name), priceRow, el("p", "plan-desc", plan.desc));
        const ul = el("ul", "plan-list addon-list");
        plan.features.forEach((feat) => ul.appendChild(el("li", "", feat)));
        const ctaBtn = el("button", "btn-secondary plan-cta addon-cta", plan.cta);
        ctaBtn.type = "button";
        ctaBtn.addEventListener("click", () => {
          state.selectedPlan = state.billing === "annual" ? plan.checkoutAnnual : plan.checkoutMonthly;
          planSelect.value = state.selectedPlan;
          renderCheckout();
          checkout.scrollIntoView({ block: "center" });
          emailInput.focus();
        });
        card.append(head, ul, ctaBtn);
        grid.appendChild(card);
        return;
      }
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
        const chosen = state.billing === "annual" ? plan.checkoutAnnual : plan.checkoutMonthly;
        if (!chosen) {
          document.getElementById("descargar")?.scrollIntoView();
          return;
        }
        state.selectedPlan = chosen;
        planSelect.value = state.selectedPlan;
        renderCheckout();
        checkout.scrollIntoView({ block: "center" });
        emailInput.focus();
      });
      card.appendChild(ctaBtn);
      grid.appendChild(card);
    });
  }

  // Re-render only the visible message when switching languages. Never repeat a
  // request, regenerate an order or discard a license that has already arrived.
  let refreshFeedback;
  function message(kind, copy) {
    refreshFeedback = () => {
      feedback.className = "checkout-feedback " + kind;
      feedback.textContent = copy(ui());
    };
    refreshFeedback();
  }

  function renderCheckout(keepFeedback = false) {
    const t = ui();
    const spec = railFor(state.rail);
    const planMeta = PLAN_PRICES[state.selectedPlan] || PLAN_PRICES.pro_monthly;
    railButtons.forEach((btn, key) => {
      btn.setAttribute("aria-selected", String(key === state.rail));
    });
    railTitle.textContent = spec.title;
    railSummary.textContent = spec.summary;
    railHint.textContent = spec.hint;
    refLabel.hidden = !spec.needsRef;
    refInput.required = Boolean(spec.needsRef);
    refInput.placeholder = spec.refPlaceholder || "";
    submitBtn.textContent = submitBtn.disabled ? t.submitting : spec.needsRef
      ? t.submitRef(spec.label, planMeta.usd)
      : spec.liveCheckout
        ? t.submitPay(spec.label, planMeta.usd)
        : t.submitAuto(spec.label);
    if (keepFeedback) refreshFeedback?.();
    else {
      refreshFeedback = null;
      feedback.textContent = "";
      feedback.className = "checkout-feedback";
    }
  }

  function syncLang(lang) {
    state.lang = lang === "es" ? "es" : "en";
    renderStaticCopy();
    renderPlans();
    renderCheckout(true);
  }

  window.addEventListener("cockpit:lang", (ev) => {
    syncLang(ev.detail || currentLang());
  });

  btnMonthly.addEventListener("click", () => {
    state.billing = "monthly";
    state.selectedPlan = swapBillingCycle(state.selectedPlan, false);
    planSelect.value = state.selectedPlan;
    renderPlans();
    renderCheckout();
  });

  btnAnnual.addEventListener("click", () => {
    state.billing = "annual";
    state.selectedPlan = swapBillingCycle(state.selectedPlan, true);
    planSelect.value = state.selectedPlan;
    renderPlans();
    renderCheckout();
  });

  function resolveBillingBase() {
    const metaBilling = typeof document !== "undefined"
      ? document.querySelector('meta[name="cockpit-billing-url"]')?.getAttribute("content")
      : "";
    return (
      (typeof window !== "undefined" && window.COCKPIT_BILLING_URL) ||
      metaBilling ||
      ""
    )
      .toString()
      .trim()
      .replace(/\/+$/, "");
  }

  function renderClaimedLicense(token) {
    const t = ui();
    feedback.replaceChildren();
    feedback.className = "checkout-feedback ok";
    refreshFeedback = () => renderClaimedLicense(token);
    const msg = el("div", "", t.claimReady);
    const box = el("div", "claim-license-box");
    const code = el("code", "claim-license-code", token);
    const copyBtn = el("button", "btn-secondary claim-copy-btn", t.copyKey);
    copyBtn.type = "button";
    copyBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(token);
        copyBtn.textContent = t.copiedKey;
        setTimeout(() => { copyBtn.textContent = t.copyKey; }, 2000);
      } catch {
        // Clipboard API may be restricted in non-HTTPS contexts.
      }
    });
    box.append(code, copyBtn);
    feedback.append(msg, box);
  }

  async function pollCheckoutClaim(claimToken, attempt = 0) {
    const billingBase = resolveBillingBase();
    if (!billingBase || !claimToken) return;
    try {
      const res = await fetch(`${billingBase}/v1/checkout/status?claim=${encodeURIComponent(claimToken)}`);
      const data = await res.json().catch(() => ({}));
      if (res.ok && data.status === "paid" && data.license_token) {
        try {
          sessionStorage.removeItem("cockpit_checkout_claim");
          localStorage.removeItem("cockpit_checkout_claim");
        } catch {}
        renderClaimedLicense(data.license_token);
        return;
      }
      message("ok", t => t.claimPending);
      if (attempt < 15) {
        setTimeout(() => { pollCheckoutClaim(claimToken, attempt + 1); }, 4000);
      } else {
        const retryBtn = el("button", "btn-secondary claim-copy-btn", ui().checkAgain);
        retryBtn.type = "button";
        retryBtn.addEventListener("click", () => pollCheckoutClaim(claimToken, 0));
        refreshFeedback = () => {
          feedback.textContent = ui().claimPending;
          retryBtn.textContent = ui().checkAgain;
          feedback.append(" ", retryBtn);
        };
        refreshFeedback();
      }
    } catch {
      message("err", t => t.claimPending);
    }
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const t = ui();
    const result = validatePricingRequest({
      email: emailInput.value,
      rail: state.rail,
      reference: refInput.value,
    });
    if (!result.ok) {
      const cleanEmail = String(emailInput.value || "").trim().toLowerCase();
      const badEmail = !/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(cleanEmail);
      const error = badEmail ? "errEmail" : !PAYMENT_RAILS[state.rail] ? "errRail" : "errRef";
      message("err", t => t[error]);
      if (badEmail) {
        emailInput.setAttribute("aria-invalid", "true");
        emailInput.focus();
      } else if (PAYMENT_RAILS[state.rail]?.needsRef) {
        refInput.setAttribute("aria-invalid", "true");
        refInput.focus();
      }
      return;
    }
    const planMeta = PLAN_PRICES[state.selectedPlan] || PLAN_PRICES.pro_monthly;
    const planId = state.selectedPlan;
    const railId = state.rail;
    const planText = () => priceLabelFor(planId);
    const railText = () => railFor(railId).label;
    const railSpec = railFor(state.rail);
    const billingBase = resolveBillingBase();

    if (billingBase) {
      submitBtn.disabled = true;
      submitBtn.textContent = t.submitting;
      try {
        if (railSpec.liveCheckout) {
          const cleanPageUrl = `${window.location.origin}${window.location.pathname}#planes`;
          const endpoint =
            railSpec.liveCheckout === "paypal"
              ? `${billingBase}/v1/checkout/paypal`
              : `${billingBase}/v1/checkout/nowpayments`;
          const res = await fetch(endpoint, {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({
              email: result.email,
              plan_id: state.selectedPlan,
              return_url: cleanPageUrl,
              cancel_url: cleanPageUrl,
            }),
          });
          const data = await res.json().catch(() => ({}));
          if (!res.ok || !data.checkout_url) {
            message("err", t => t.serverError(res.status));
            return;
          }
          if (!isSafeCheckoutUrl(data.checkout_url)) {
            message("err", t => t.unsafeRedirect);
            return;
          }
          if (data.claim_token) {
            try {
              sessionStorage.setItem("cockpit_checkout_claim", data.claim_token);
              localStorage.removeItem("cockpit_checkout_claim");
            } catch {}
          }
          feedback.replaceChildren();
          feedback.className = "checkout-feedback ok";
          const link = el("a", "claim-checkout-link");
          link.href = data.checkout_url;
          link.rel = "noopener noreferrer";
          refreshFeedback = () => {
            link.textContent = ui().openCheckoutLink(railText());
            feedback.replaceChildren(ui().redirecting(railText()) + " ", link);
          };
          refreshFeedback();
          window.location.assign(data.checkout_url);
          return;
        }

        const endpoint = railSpec.needsRef ? `${billingBase}/v1/orders/manual` : `${billingBase}/v1/waitlist`;
        const payload = railSpec.needsRef
          ? { email: result.email, planId: state.selectedPlan, channel: state.rail, reference: result.reference }
          : { email: result.email, plan_id: state.selectedPlan, rail: state.rail, reference: result.reference };
        const res = await fetch(endpoint, {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify(payload),
        });
        const data = await res.json().catch(() => ({}));
        if (!res.ok) {
          message("err", t => t.serverError(res.status));
          return;
        }
        const id = data.order_id || data.lead_id || result.orderId;
        message("ok", t => t.okServer(id, planText(), railText(), result.email));
        return;
      } catch {
        // Fallback to local confirmation below if previewing offline.
      } finally {
        submitBtn.disabled = false;
        renderCheckout(true);
      }
    }

    message("ok", t => railSpec.needsRef
      ? t.okManual(result.orderId, planText(), railText(), result.reference, result.email)
      : t.okWaitlist(result.orderId, planText(), planMeta.usd, railText(), result.email));
  });

  renderStaticCopy();
  renderPlans();
  renderCheckout();

  // Check post-checkout return query (`?checkout=success&claim=...` or `?checkout=cancel`).
  try {
    localStorage.removeItem("cockpit_checkout_claim");
    const params = new URLSearchParams(window.location.search);
    const urlClaim = params.get("claim");
    if (urlClaim) {
      sessionStorage.setItem("cockpit_checkout_claim", urlClaim);
      params.delete("claim");
      const cleanQuery = params.toString();
      const cleanUrl = `${window.location.pathname}${cleanQuery ? `?${cleanQuery}` : ""}${window.location.hash || ""}`;
      history.replaceState(history.state, "", cleanUrl);
    }
    const status = params.get("checkout");
    if (status === "cancel") {
      message("err", t => t.checkoutCancelled);
    } else if (status === "success") {
      const claim = urlClaim || sessionStorage.getItem("cockpit_checkout_claim") || "";
      if (claim) {
        pollCheckoutClaim(claim, 0);
      }
    }
  } catch {
    // Ignore storage/URL parsing issues in restricted environments.
  }
}

if (typeof document !== "undefined") {
  mountPricingSection();
}
