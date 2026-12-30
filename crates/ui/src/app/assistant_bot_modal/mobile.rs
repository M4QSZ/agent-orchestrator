//! One-shot editor for trusted phones. The regular state snapshot carries no
//! editor thumbnails, personality, notes or local paths for this feature.
use super::desktop_pet::beta_raster::BetaDesign;
use super::desktop_pet::simple::{COLORS, EYES, SHAPES, Simple};
use super::*;
use serde_json::{Value, json};

fn revision(bot: &PersonalBotConfig) -> String {
    json!([bot.display_name(), bot.pet_id(), bot.accent_rgb_u32()]).to_string()
}

// Render only the selected combination after the phone stops changing
// settings. No extra images travel in the recurring chat snapshot.
fn preview(request: &Value) -> Result<Value, String> {
    let id = request["pet"].as_str().ok_or("Figura inválida")?;
    let color = request["color"]
        .as_str()
        .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .ok_or("Color inválido")?;
    let image = if id.is_empty() {
        desktop_pet::mobile_icon("", "head", color)
    } else if let Some(beta) = BetaDesign::parse(id) {
        desktop_pet::mobile_icon(&beta.with_color(color).id(), "idle", color)
    } else {
        let mut simple = Simple::parse(id).ok_or("Figura inválida")?;
        simple.color = color;
        desktop_pet::mobile_icon(&simple.id(), "idle", color)
    };
    Ok(json!({"image":image.ok_or("No hay vista previa")?}))
}

fn catalog(current: Option<&PersonalBotConfig>) -> Value {
    let color = current.map_or(COLORS[4], PersonalBotConfig::accent_rgb_u32);
    let mut design = current
        .and_then(|b| b.pet_id())
        .and_then(Simple::parse)
        .unwrap_or(Simple {
            shape: 0,
            eyes: 0,
            color,
        });
    design.color = color;
    let tile = |id: String, label: &str| {
        let image = desktop_pet::mobile_icon(&id, "idle", color);
        json!({"id":id,"label":label,"image":image})
    };
    let shapes: Vec<_> = SHAPES
        .iter()
        .enumerate()
        .map(|(shape, &(_, label))| tile(Simple { shape, ..design }.id(), label))
        .collect();
    let eyes: Vec<_> = EYES
        .iter()
        .enumerate()
        .map(|(eyes, &(_, label))| tile(Simple { eyes, ..design }.id(), label))
        .collect();
    // Pixel pets have been retired; paired devices use our full vector shape catalog.
    let pets: Vec<Value> = Vec::new();
    json!({
        "name": current.map_or("",PersonalBotConfig::display_name),
        "pet": current.map_or(orchestrator_core::pet_beta::DEFAULT_PET_ID, |b| b.pet_id().unwrap_or("")),
        "color": format!("{color:06x}"),
        "removable": current.is_some_and(|bot| bot.profile_id != 0),
        "rev": current.map(revision).unwrap_or_default(),
        "shapes": shapes, "eyes":eyes, "pets":pets,
        "colors": COLORS.iter().map(|c| format!("{c:06x}")).collect::<Vec<_>>()
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    op: String,
    thread: ThreadId,
    create: bool,
    rev: String,
    name: String,
    pet: String,
    color: String,
}

impl Save {
    fn apply(&self, bots: &mut BotProfiles) -> Result<u64, String> {
        let name = self.name.trim();
        let color = self.color.to_ascii_lowercase();
        if self.op != "save"
            || name.is_empty()
            || name.chars().count() > 40
            || name.chars().any(char::is_control)
            || color.len() != 6
            || !color.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("Nombre o color inválido".into());
        }
        let pet = if self.pet.is_empty() {
            None
        } else if let Some(beta) = BetaDesign::parse(&self.pet) {
            let rgb = u32::from_str_radix(&color, 16).map_err(|_| "Color inválido")?;
            Some(beta.with_color(rgb).id())
        } else if let Some(mut s) = Simple::parse(&self.pet) {
            s.color = u32::from_str_radix(&color, 16).map_err(|_| "Color inválido")?;
            Some(s.id())
        } else {
            return Err("Figura desconocida".into());
        };
        let existing = bots
            .iter()
            .find(|b| thread_of(b) == Some(self.thread))
            .cloned();
        let mut draft = if let Some(current) = existing {
            // A response can be lost switching between LAN and relay. Repeating
            // the same save never creates another chat or rewinds a later edit.
            if current.display_name() == name
                && current.pet_id == pet
                && format!("{:06x}", current.accent_rgb_u32()) == color
            {
                return Ok(current.profile_id);
            }
            if self.create || self.rev != revision(&current) {
                return Err("El perfil cambió. Vuelve a abrirlo.".into());
            }
            current
        } else if self.create && !bots.retired_threads().any(|id| AgentId::from_uuid_str(id)==Some(self.thread)) {
            PersonalBotConfig::new_profile(name.into())?
        } else {
            return Err("Perfil no disponible".into());
        };
        let id = draft.profile_id;
        draft.name = name.to_owned();
        draft.accent_hex = format!("#{color}");
        draft.use_icon();
        draft.pet_id = pet;
        bots.save_draft(&draft, self.create)?;
        bots.get_mut(id)?.bot_thread_id = Some(self.thread.to_string());
        Ok(id)
    }
}

impl AgentCockpitApp {
    pub(in crate::app) fn mobile_assistant(
        &mut self,
        request: Value,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if request["op"] == "preview" {
            return preview(&request);
        }
        if request["op"] == "catalog" {
            let current = if let Some(thread) = request.get("thread") {
                let bot = thread
                    .as_str()
                    .and_then(AgentId::from_uuid_str)
                    .and_then(|id| self.bot_for_thread(id))
                    .ok_or("Perfil no disponible")?;
                Some(bot)
            } else {
                None
            };
            return Ok(catalog(current));
        }
        if request["op"] == "remove" {
            let tid = request["thread"].as_str().and_then(AgentId::from_uuid_str).ok_or("Chat no disponible")?;
            if request["confirmed"] != true || !self.threads.iter().any(|th|
                th.id == tid && th.is_assistant_bot && !th.history_busy() && !th.is_trashed() && !th.archived) {
                return Err("Confirma la eliminación cuando el chat esté libre.".into());
            }
            let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
                let id = bots.additional_assistants.iter()
                    .find(|bot| thread_of(bot) == Some(tid) && request["rev"] == revision(bot))
                    .map(|b| b.profile_id).ok_or("Perfil no disponible")?;
                bots.remove_secondary(id)
            })?;
            self.install_bot_profiles(profiles);
            self.save_workspace_snapshot();
            cx.notify();
            return Ok(json!({"removed":tid}));
        }
        let form: Save = serde_json::from_value(request).map_err(|_| "Formulario inválido")?;
        if self
            .threads
            .iter()
            .any(|t| t.id == form.thread && (!t.is_assistant_bot || t.is_trashed() || t.archived))
        {
            return Err("Chat no disponible".into());
        }
        let mut selected = None;
        let profiles = update_bot_profiles(&self.assistant_bots, |bots| {
            selected = Some(form.apply(bots)?);
            Ok(())
        })
        .map_err(|_| "No se pudo guardar. Revisa el perfil e inténtalo de nuevo.")?;
        self.install_bot_profiles(profiles);
        self.restore_bot_threads();
        let id = selected
            .and_then(|p| self.ensure_bot_thread(p))
            .ok_or("Chat no disponible")?;
        self.save_workspace_snapshot();
        cx.notify();
        Ok(json!({"thread":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mobile_preview_tracks_color_and_rejects_unknown_figures() {
        let mut req = json!({"pet":"simple:4:2:ffffff", "color":"55bb77"});
        let a = preview(&req).unwrap();
        req["color"] = json!("00ee11");
        assert_ne!(a, preview(&req).unwrap());
        req["pet"] = json!("simple:100:0:000000");
        assert!(preview(&req).is_err());
        req["pet"] = json!("");
        assert!(preview(&req).is_ok());
    }

    #[test]
    fn mobile_profiles_are_idempotent_private_and_reject_stale_edits() {
        let mut bots = BotProfiles::default();
        let primary = bots.primary.clone();
        let mut form = Save {
            op: "save".into(),
            thread: ThreadId::new(),
            create: true,
            rev: String::new(),
            name: "Nico".into(),
            pet: "simple:12:0:55bb77".into(),
            color: "55bb77".into(),
        };
        let id = form.apply(&mut bots).unwrap();
        assert_eq!(form.apply(&mut bots).unwrap(), id);
        assert_eq!(bots.iter().count(), 2);
        let bot = bots.get_mut(id).unwrap();
        bot.memory_notes.push("private-fixture".into());
        let choices = catalog(Some(bot));
        assert_eq!(catalog(None)["pet"], orchestrator_core::pet_beta::DEFAULT_PET_ID);
        assert_eq!(choices["removable"], true);
        assert_eq!(catalog(Some(&primary))["removable"], false);
        assert!(!choices.to_string().contains("private-fixture"));
        assert_eq!(choices["pets"].as_array().unwrap().len(), 0);
        assert_eq!(choices["shapes"].as_array().unwrap().len(), 16);
        form.create = false;
        form.rev = revision(bot);
        form.pet = "simple:15:2:ffffff".into();
        form.apply(&mut bots).unwrap();
        assert_eq!(
            bots.get_mut(id).unwrap().pet_id(),
            Some("simple:15:2:55bb77")
        );
        form.name = "Cambio obsoleto".into();
        assert!(form.apply(&mut bots).is_err());
        form.rev = revision(bots.get_mut(id).unwrap());
        form.pet = "rana".into();
        assert!(form.apply(&mut bots).is_err());
        form.pet.clear();
        form.apply(&mut bots).unwrap();
        assert!(bots.get_mut(id).unwrap().pet_id().is_none());
        assert_eq!(bots.get_mut(id).unwrap().memory_notes, ["private-fixture"]);
        assert_eq!(primary, bots.primary);
    }
}
