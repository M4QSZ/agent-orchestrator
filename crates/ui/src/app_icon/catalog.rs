use super::Icons;
use std::path::Path;

pub(super) const KEYS: [&str; 7] = [
    "original",
    "candy",
    "hologram",
    "neon",
    "fluted",
    "schoolbook",
    "spectrum",
];

pub(super) const EN: [&str; 7] = [
    "Original",
    "Candy",
    "Hologram",
    "Neon",
    "Fluted",
    "Schoolbook",
    "Spectrum",
];

pub(super) const ES: [&str; 7] = [
    "Original",
    "Dulce",
    "Holograma",
    "Neón",
    "Estriado",
    "Cuaderno",
    "Espectro",
];

pub(super) fn read(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|key| KEYS.iter().position(|&s| s == key.trim()))
        .unwrap_or(0)
}

pub(super) fn save(path: &Path, index: usize) -> bool {
    orchestrator_runtime::workspace_state::atomic_write_bytes(path, KEYS[index].as_bytes()).is_ok()
}

pub(super) const COCKPIT: Icons = [
    include_bytes!("../../assets/cockpit-icon-512.png"),
    include_bytes!("../../assets/app-icons/candy.png"),
    include_bytes!("../../assets/app-icons/hologram.png"),
    include_bytes!("../../assets/app-icons/neon.png"),
    include_bytes!("../../assets/app-icons/fluted.png"),
    include_bytes!("../../assets/app-icons/schoolbook.png"),
    include_bytes!("../../assets/app-icons/spectrum.png"),
];
