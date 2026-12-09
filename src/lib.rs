//! OpenProcyon Editor as a library: the binary (`main.rs`) is the Bevy app and its panels; everything that can be tested headless
//! lives in these modules. It ships no game content and reads only what the player imported with the engine (docs/roadmap.md).

pub mod checks;
pub mod class_copy;
pub mod compare;
pub mod delete;
pub mod dotenv;
pub mod edit;
pub mod entity_list;
pub mod export;
pub mod form;
pub mod game_path;
pub mod launch;
pub mod layout;
pub mod map;
pub mod map_edit;
pub mod map_view;
pub mod maps_panel;
pub mod memo;
pub mod mission;
pub mod missions_panel;
pub mod new_base;
pub mod new_mod;
pub mod overlay;
pub mod playtest_panel;
pub mod preview;
pub mod project;
pub mod project_panel;
pub mod recent;
pub mod schema_form;
pub mod ship_name;
pub mod ship_view;
pub mod ships_panel;
pub mod startup;
pub mod theme;
pub mod update_check;
pub mod weapons_panel;
