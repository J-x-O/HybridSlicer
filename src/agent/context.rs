//! What the agent knows about HybridSlicer: its names, how it should work, the tools it gets and
//! which calls wait for the person's Allow. Read on the agent's threads, so nothing here holds
//! the plate.

use craft_agent::{AgentContext, Review};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

/// The tools that read a file from the person's computer or write one: they wait for an Allow
/// while "Ask first" is on.
const FILE_TOOLS: [&str; 3] = ["open_model", "inspect_model", "save_print"];

/// The tools that only look: everything else changes the plate or the settings.
const READING: [&str; 5] = ["window_state", "list_catalog", "describe_settings", "inspect_model", "view_picture"];

/// HybridSlicer to craft-agent.
#[derive(Default)]
pub struct HybridContext {
    /// After a request that changed the plate, the agent looks at a picture (Preferences › Agent).
    pub review: AtomicBool,
}

impl HybridContext {
    pub fn new(review: bool) -> Self {
        Self { review: AtomicBool::new(review) }
    }
}

const INSTRUCTIONS: &str = "You work inside HybridSlicer, a slicer for filament (FDM) and resin (MSLA) 3D printers. \
The person sees the same window you change: the plate with its models, the printer, the material and the print settings. \
Work on what is open; don't start over unless asked.\n\
- Start with window_state to see the mode (filament or resin), the printer, the materials, the print profile and the models on the plate with their ids.\n\
- Printers, filaments, resins and print profiles are chosen by name with choose; list_catalog lists the names.\n\
- Settings are changed with change_settings, by the names describe_settings lists for that group. Only change what the request asks for.\n\
- Resin prints need supports: auto_supports places them. For filament, supports are the print setting \"support\" (none, normal, tree, organic).\n\
- slice slices the plate and answers when it is done, with print time, material and warnings. Slice again after changing anything.\n\
- save_print saves the sliced print; models are opened and prints saved only inside the agent folders.\n\
- Changes to the models on the plate (adding, moving, deleting, supports) can be undone by the person with Ctrl+Z, and by you with undo. Settings, materials, the printer and the mode are not undone: say what they were before you change them.\n\
End with a short summary in plain words of what you changed and what came out (print time, material, warnings).";

impl AgentContext for HybridContext {
    fn app_id(&self) -> &str {
        "hybridslicer"
    }

    fn app_name(&self) -> &str {
        "HybridSlicer"
    }

    fn instructions(&self) -> String {
        INSTRUCTIONS.to_owned()
    }

    fn mcp_instructions(&self) -> Option<String> {
        Some("Tools of the open HybridSlicer window. Lengths are mm, speeds mm/s, temperatures degrees C, densities percent. Object ids come from window_state.".to_owned())
    }

    fn approval(&self, tool: &str, args: &Value) -> Option<String> {
        if !FILE_TOOLS.contains(&tool) {
            return None;
        }
        let what = crate::i18n::tr(match tool {
            "save_print" => "saves the print to a file",
            _ => "reads a model file",
        });
        let path = args.get("path").and_then(Value::as_str).map(str::to_owned).or_else(|| args.get("paths").map(|p| p.to_string()));
        Some(match path {
            Some(p) => format!("{what} ({p})"),
            None => what.to_owned(),
        })
    }

    fn mutating(&self, tool: &str, _args: &Value) -> bool {
        !READING.contains(&tool) && tool != "save_print"
    }

    fn tool_title(&self, tool: &str, args: &Value) -> String {
        if tool == craft_agent::skills::TOOL_NAME {
            return format!("Skill: {}", args.get("name").and_then(Value::as_str).unwrap_or(""));
        }
        let title = match tool {
            "window_state" => "Look at the window",
            "list_catalog" => "List printers and materials",
            "describe_settings" => "Read the setting names",
            "inspect_model" => "Inspect a model file",
            "set_mode" => "Switch filament or resin",
            "choose" => "Choose printer or material",
            "change_settings" => "Change settings",
            "open_model" => "Open models",
            "add_shape" => "Add a shape",
            "select" => "Select models",
            "transform" => "Move, turn or resize",
            "arrange" => "Arrange the plate",
            "delete_objects" => "Delete models",
            "auto_supports" => "Place supports",
            "slice" => "Slice the plate",
            "save_print" => "Save the print",
            "view_picture" => "Look at the plate",
            "undo" => "Undo",
            other => return other.to_owned(),
        };
        crate::i18n::tr(title).to_owned()
    }

    fn review(&self) -> Option<Review> {
        self.review.load(Ordering::Relaxed).then(|| {
            Review::new("view_picture", json!({}), "This is the window after your changes. Check that the plate looks as the request asked; fix what doesn't, or say what is left.")
        })
    }
}

/// The window's tools, as MCP lists them. The ones the `--mcp` server has too keep its names and
/// arguments.
pub fn tool_list() -> Vec<Value> {
    let ids = json!({"type": "array", "items": {"type": "integer"}, "description": "Object ids from window_state. Leave out for the selected models (or all, when none is selected)."});
    let shared = crate::mcp::tool_list();
    let mut tools: Vec<Value> = shared
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| matches!(t.get("name").and_then(Value::as_str), Some("list_catalog" | "describe_settings" | "inspect_model")))
        .cloned()
        .collect();
    let read = json!({"readOnlyHint": true});
    tools.extend([
        json!({"name": "window_state", "description": "What the window shows now: mode, stage, printer, materials, print profile and its changed settings, the models on the plate (id, name, position, size, selected, supports) and the last slice.", "inputSchema": {"type": "object", "properties": {}}, "annotations": read}),
        json!({"name": "set_mode", "description": "Switch between the filament (FDM) and resin (MSLA) printer.", "inputSchema": {"type": "object", "properties": {"mode": {"type": "string", "enum": ["filament", "resin"]}}, "required": ["mode"]}}),
        json!({"name": "choose", "description": "Choose the printer, the material and the print profile of the current mode by name from list_catalog (a unique part of the name is enough). Give only what should change.", "inputSchema": {"type": "object", "properties": {
            "printer": {"type": "string"},
            "filaments": {"type": "array", "items": {"type": "string"}, "description": "Filament mode: one name per tool head, in order."},
            "resin": {"type": "string", "description": "Resin mode: the resin."},
            "profile": {"type": "string", "description": "The print profile, e.g. \"0.20 mm Balanced\"."}
        }}}),
        json!({"name": "change_settings", "description": "Change settings by name (describe_settings lists them). Changes the open profile, printer or material; the person can save them as a preset.", "inputSchema": {"type": "object", "properties": {
            "group": {"type": "string", "enum": ["filament_process", "filament_printer", "filament", "resin_process", "resin_printer", "resin_material"]},
            "values": {"type": "object", "description": "Setting names and their new values, e.g. {\"walls\": 3, \"infill_density\": 20}."},
            "slot": {"type": "integer", "minimum": 1, "description": "Group filament: only this tool head's filament (1-based). Leave out for all."}
        }, "required": ["group", "values"]}}),
        json!({"name": "open_model", "description": "Add model files (STL, OBJ, 3MF, PLY, glTF/GLB, FBX, STEP) to the plate. Only files inside the agent folders.", "inputSchema": {"type": "object", "properties": {"paths": {"type": "array", "items": {"type": "string"}}}, "required": ["paths"]}}),
        json!({"name": "add_shape", "description": "Add a ready-made shape to the plate.", "inputSchema": {"type": "object", "properties": {"shape": {"type": "string", "enum": ["bear", "cube", "cylinder", "sphere"]}}, "required": ["shape"]}}),
        json!({"name": "select", "description": "Select models, as a click on them would.", "inputSchema": {"type": "object", "properties": {"objects": {"type": "array", "items": {"type": "integer"}}, "all": {"type": "boolean"}}}}),
        json!({"name": "transform", "description": "Move, turn or resize models. Positions are the model's middle on the bed in mm; the model stays on the plate.", "inputSchema": {"type": "object", "properties": {
            "objects": ids.clone(),
            "x": {"type": "number"}, "y": {"type": "number"},
            "rotate_x": {"type": "number", "description": "Degrees to turn by, around the left-right axis."},
            "rotate_y": {"type": "number", "description": "Degrees to turn by, around the front-back axis."},
            "rotate_z": {"type": "number", "description": "Degrees to turn by, around the upright axis."},
            "scale": {"type": "number", "description": "Size as a factor of the original, the same on every axis (1 = original)."}
        }}}),
        json!({"name": "arrange", "description": "Arrange all models on the plate so none overlap.", "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "delete_objects", "description": "Remove models from the plate.", "inputSchema": {"type": "object", "properties": {"objects": ids.clone()}}}),
        json!({"name": "auto_supports", "description": "Resin mode: lift the models and place supports where they need holding, following the resin print settings.", "inputSchema": {"type": "object", "properties": {"objects": ids.clone()}}}),
        json!({"name": "slice", "description": "Slice the plate with the current settings; answers when done with print time, material, cost, layer count and warnings.", "inputSchema": {"type": "object", "properties": {}}}),
        json!({"name": "save_print", "description": "Save the sliced print: G-code for filament, the printer's file for resin. Only inside the agent folders. Slice first.", "inputSchema": {"type": "object", "properties": {"path": {"type": "string", "description": "The file to write; its ending picks the resin format (e.g. .ctb, .goo, .sl1)."}}, "required": ["path"]}}),
        json!({"name": "view_picture", "description": "A picture of the window as the person sees it now.", "inputSchema": {"type": "object", "properties": {}}, "annotations": read}),
        json!({"name": "undo", "description": "Take back the last change to the plate.", "inputSchema": {"type": "object", "properties": {}}}),
    ]);
    tools
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_wait_for_an_allow_and_plate_changes_do_not() {
        let c = HybridContext::new(true);
        assert!(c.approval("save_print", &json!({"path": "/tmp/a.gcode"})).unwrap().contains("/tmp/a.gcode"));
        assert!(c.approval("open_model", &json!({"paths": ["a.stl"]})).is_some());
        assert_eq!(c.approval("change_settings", &json!({"group": "filament_process", "values": {"walls": 3}})), None);
        assert_eq!(c.approval("slice", &json!({})), None);
        assert!(c.mutating("auto_supports", &json!({})));
        assert!(!c.mutating("window_state", &json!({})));
        assert!(c.review().is_some());
        c.review.store(false, Ordering::Relaxed);
        assert!(c.review().is_none());
    }

    #[test]
    fn every_tool_has_a_schema_and_a_unique_name() {
        let tools = tool_list();
        let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object" && t["description"].as_str().is_some_and(|d| !d.is_empty())));
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        for shared in ["list_catalog", "describe_settings", "inspect_model"] {
            assert!(names.contains(&shared), "{shared} comes from the --mcp server");
        }
        // Every tool has a title of its own in the conversation.
        let c = HybridContext::new(false);
        for name in &names {
            assert_ne!(c.tool_title(name, &json!({})), *name);
        }
    }
}
