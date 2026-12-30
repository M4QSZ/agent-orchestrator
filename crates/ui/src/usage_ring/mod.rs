//! Indicadores visuales de estado, marcas de proveedores de IA y tooltip de cuotas.
//!
//! Estructura del módulo (cada archivo <= 300 líneas):
//! - [`animations`]: arco orbital (`orbital_arc`), ondas de pensamiento (`thinking_ripple`)
//!   y anillo de cuota (`mini_ring`).
//! - [`branding`]: rasterización oficial de Gemini (`gemini_four_color_mark`), iconos SVG
//!   y paleta de color por modelo/proveedor (`brand_accent_for_model`, `provider_mark*`).
//! - [`tooltip`]: tarjeta rica de cuotas disponibles (`tooltip`, `remaining_color`, `quota_label`).

mod animations;
mod branding;
mod liquid_logo;
mod shimmer;
mod tooltip;

#[cfg(test)]
mod tests;

pub use animations::{mini_ring, orbital_arc, sidebar_thinking_ripple};
pub use shimmer::{editorial_shimmer_text, thinking_breath_dot};
pub(crate) use animations::{
    AnimCadence, UiJankCircuitBreaker, active_anim_subscriber_summary,
    effective_anim_interval_ms, is_anim_circuit_breaker_active, next_shared_anim_id,
    set_anim_circuit_breaker, shared_anim_elapsed_secs, subscribe_shared_anim_entity_with,
    unsubscribe_shared_anim,
};
pub use branding::{
    brand_accent_for_model, provider_brand_key, provider_mark, provider_mark_by_slug,
    provider_mark_for_model,
};
pub use liquid_logo::cockpit_liquid_quota;
pub use tooltip::{quota_label, remaining_color, tooltip};
