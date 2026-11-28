//! Tipos de datos y formateadores de referencias para el Explorer de Roblox Studio.

use serde::{Deserialize, Serialize};

/// Información de una instancia abierta de Roblox Studio conectada por MCP.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StudioInstanceInfo {
    pub id: String,
    pub name: String,
    pub mode: String,
    pub available_datamodels: Vec<String>,
    pub focused_datamodel: String,
}

/// Nodo individual del árbol `DataModel` devuelto por `search_game_tree`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RobloxTreeNode {
    pub name: String,
    pub class_name: String,
    pub full_path: String,
    pub parent_name: Option<String>,
    pub unexplored_child_count: u32,
    pub child_summary: Option<String>,
}

impl RobloxTreeNode {
    /// Indica si el nodo posee hijos sin explorar o un resumen de hijos.
    pub fn has_children(&self) -> bool {
        self.unexplored_child_count > 0
            || self
                .child_summary
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    /// Token exacto que se inserta en el composer al hacer clic o arrastrar.
    /// Ejemplo: `game.ReplicatedStorage.Modules.Foo [ModuleScript]`.
    pub fn composer_ref(&self) -> String {
        if self.class_name == "DataModel" || self.full_path.trim().is_empty() {
            return "game [DataModel]".to_string();
        }
        let clean = self
            .full_path
            .strip_prefix("game.")
            .unwrap_or(&self.full_path);
        format!("game.{clean} [{}]", self.class_name)
    }

    /// Insignia corta de clase mostrada a la derecha de cada fila del Explorer.
    pub fn short_class_badge(&self) -> &'static str {
        match self.class_name.as_str() {
            "ModuleScript" => "Module",
            "LocalScript" => "Local",
            "Script" => "Script",
            "RemoteEvent" => "RemoteEv",
            "RemoteFunction" => "RemoteFn",
            "BindableEvent" => "BindEv",
            "BindableFunction" => "BindFn",
            "Folder" => "Folder",
            "Model" => "Model",
            "MeshPart" => "Mesh",
            "Part" | "WedgePart" | "CornerWedgePart" | "TrussPart" => "Part",
            "UnionOperation" => "Union",
            "ScreenGui" => "ScreenGui",
            "Frame" | "ScrollingFrame" => "Frame",
            "TextLabel" | "TextButton" | "TextBox" => "Text",
            "ImageLabel" | "ImageButton" => "Image",
            "Sound" => "Sound",
            "Tool" => "Tool",
            "Workspace" => "Service",
            "ReplicatedStorage" | "ServerScriptService" | "ServerStorage" | "StarterGui"
            | "StarterPlayer" | "StarterPack" | "Lighting" | "Players" | "Teams"
            | "SoundService" | "MaterialService" | "ReplicatedFirst" | "TextChatService" => {
                "Service"
            }
            _ => "",
        }
    }
}

/// Snapshot compacto de propiedades, atributos y descendientes devuelto por `inspect_instance`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RobloxNodeInspect {
    pub name: String,
    pub class_name: String,
    pub path: String,
    pub properties: Vec<(String, String)>,
    pub attributes: Vec<(String, String)>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub children_count: u32,
    pub total_descendants: u32,
}

impl RobloxNodeInspect {
    /// Referencia corta lista para insertar en el composer.
    pub fn composer_ref(&self) -> String {
        let clean = self.path.strip_prefix("game.").unwrap_or(&self.path);
        format!("game.{clean} [{}]", self.class_name)
    }

    /// Resumen compacto de bajo consumo de tokens para adjuntar al prompt.
    pub fn compact_prompt_snippet(&self) -> String {
        let clean = self.path.strip_prefix("game.").unwrap_or(&self.path);
        let mut lines = vec![format!(
            "[Studio Ref: game.{clean} ({}) · {} hijos / {} desc.]",
            self.class_name, self.children_count, self.total_descendants
        )];
        if !self.properties.is_empty() {
            let props = self
                .properties
                .iter()
                .take(8)
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("  props: {props}"));
        }
        if !self.attributes.is_empty() {
            let attrs = self
                .attributes
                .iter()
                .take(6)
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("  attrs: {attrs}"));
        }
        if !self.tags.is_empty() {
            let tags = self.tags.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
            lines.push(format!("  tags: {tags}"));
        }
        lines.join("\n")
    }
}
