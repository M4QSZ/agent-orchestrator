# Cockpit (Claude Code Project Guide)

Lee y sigue siempre [@AGENTS.md](./AGENTS.md) para arquitectura, uso de cada IA y flujo seguro de auto-edición.
Para comprobar estado real, rutas y cuotas en tiempo real de los 4 motores, llama primero al tool MCP `cockpit_app_status`.
Para verificar compilación/tests sin cerrar Cockpit usa `cockpit_self_rebuild` (`apply_and_restart: false`), y para aplicar recompilación `--release` con reinicio usa `cockpit_self_rebuild` (`apply_and_restart: true`).
