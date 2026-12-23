// =============================================================================
//  MOBA 3D MAP EDITOR (Standalone Module — Launched via `--map-editor`)
//  Full WYSIWYG Bevy 0.20 in-engine map editor with surgical `config.ron` save.
// =============================================================================

use bevy::asset::RenderAssetUsages;
use bevy::camera::Hdr;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::input::ButtonState;
use bevy::light::{CascadeShadowConfigBuilder, GlobalAmbientLight, NotShadowCaster};
use bevy::picking::hover::Hovered;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui_widgets::Button as UiButton;
use bevy::window::{PrimaryWindow, WindowResolution};
use moba_shared::{
    align_canyon_mountains_to_rim, apply_collider_offset, canyon_sample_height, is_left_of_river, CoverKind,
    CustomStairDef, ElevationZoneDef, GameConfig, LaneId, ModelTransformConfig, MountainDef, NeutralCampDef,
    ObstacleDef, PondDef, TeamId, TreeDef, TreeSize, TurretDef, WaterfallDef,
};
use std::collections::HashSet;
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use crate::vfx_client::{
    build_canyon_terrain_and_river_meshes, build_curved_waterfall_mesh, build_custom_stair_mesh,
    build_elevation_zone_mesh, build_pond_disc_mesh, PondWaterMaterial, PondWaterUniforms,
    WaterSurfaceMaterial, WaterUniforms,
};

// -----------------------------------------------------------------------------
// Entry Point
// -----------------------------------------------------------------------------

pub fn run_map_editor() {
    let config_path = resolve_config_ron_path();
    let config = GameConfig::load_from_file(&config_path.to_string_lossy());
    let assets_dir = crate::client_assets_dir();
    let available_models = scan_available_glb_models(&assets_dir);

    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: format!("MOBA 3D Map Editor — {}", config_path.display()),
                    resolution: WindowResolution::new(1600, 960),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: assets_dir.to_string_lossy().into_owned(),
                ..default()
            }),
        MaterialPlugin::<WaterSurfaceMaterial>::default(),
        MaterialPlugin::<PondWaterMaterial>::default(),
    ))
    .insert_resource(ClearColor(Color::srgb(0.08, 0.11, 0.15)))
    .insert_resource(EditorState::new(config, config_path, available_models))
    .add_systems(Startup, (setup_editor_scene, setup_editor_ui))
    .add_systems(
        Update,
        (
            editor_numeric_input_system,
            editor_camera_controls,
            editor_ui_button_interactions,
            editor_keyboard_shortcuts,
            editor_viewport_picking_and_drag,
            editor_apply_rebuilds,
            editor_draw_gizmos,
            editor_update_inspector_ui,
            editor_update_numeric_fields_ui,
            editor_animate_water,
        )
            .chain(),
    );

    app.run();
}

fn resolve_config_ron_path() -> PathBuf {
    for candidate in ["config.ron", "../../config.ron", "../config.ron"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }
    let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("config.ron"))
        .unwrap_or_else(|| PathBuf::from("config.ron"));
    if manifest_root.is_file() {
        return manifest_root;
    }
    panic!("خطای ادیتور مپ: فایل config.ron پیدا نشد! ادیتور را از ریشه پروژه یا پوشه moba_client اجرا کنید.");
}

fn scan_available_glb_models(assets_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let models_dir = assets_dir.join("models");
    if let Ok(entries) = std::fs::read_dir(&models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf"))
                .unwrap_or(false)
            {
                if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                    out.push(format!("models/{}", fname));
                }
            }
        }
    }
    out.sort();
    if out.is_empty() {
        out.push("models/tree2.glb".to_string());
        out.push("models/tree4.glb".to_string());
        out.push("models/wall.glb".to_string());
    }
    out
}

fn custom_glb_exists(model_path: &str) -> bool {
    if model_path.trim().is_empty() {
        return false;
    }
    crate::client_assets_dir().join(model_path).is_file()
}

// -----------------------------------------------------------------------------
// Editor Data Types & State
// -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum EditorCategory {
    Tree,
    Mountain,
    Waterfall,
    Pond,
    Turret,
    Barracks,
    Fountain,
    Ancient,
    Obstacle,
    NeutralCamp,
    SwingPoint,
    Terrain,
    LaneWaypoint,
    EntranceStair,
    ElevationZone,
    ElevationVertex,
    CustomStair,
    RoshanPit,
}

impl EditorCategory {
    fn label(self) -> &'static str {
        match self {
            Self::Tree => "Tree",
            Self::Mountain => "Mountain",
            Self::Waterfall => "Waterfall",
            Self::Pond => "Pond",
            Self::Turret => "Turret",
            Self::Barracks => "Barracks",
            Self::Fountain => "Fountain",
            Self::Ancient => "Ancient",
            Self::Obstacle => "Obstacle",
            Self::NeutralCamp => "NeutralCamp",
            Self::SwingPoint => "SwingPoint",
            Self::Terrain => "Terrain",
            Self::LaneWaypoint => "LaneWaypoint",
            Self::EntranceStair => "EntranceStair",
            Self::ElevationZone => "ElevationZone",
            Self::ElevationVertex => "ElevationVertex",
            Self::CustomStair => "CustomStair",
            Self::RoshanPit => "RoshanPit",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct SelectionKey {
    category: EditorCategory,
    index: usize,
    sub_index: usize, // used for LaneWaypoint (wp index) or EntranceStair (0=Dawn, 1=Dusk)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EditorToolMode {
    Select,
    PlaceTree,
    PlaceMountain,
    PlaceObstacle,
    PlaceWaterfall,
    PlacePond,
    PlaceCamp,
    PlaceTurret,
    PlaceElevationHigh,
    PlaceElevationLow,
    PlaceStair,
}

impl EditorToolMode {
    fn label(self) -> &'static str {
        match self {
            Self::Select => "SELECT",
            Self::PlaceTree => "+ TREE",
            Self::PlaceMountain => "+ MTN",
            Self::PlaceObstacle => "+ OBSTACLE",
            Self::PlaceWaterfall => "+ WATERFALL",
            Self::PlacePond => "+ POND",
            Self::PlaceCamp => "+ CAMP",
            Self::PlaceTurret => "+ TURRET",
            Self::PlaceElevationHigh => "+ HIGH",
            Self::PlaceElevationLow => "+ LOW",
            Self::PlaceStair => "+ STAIR",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InspectorTab {
    Object,
    Canyon,
}

#[derive(Resource)]
struct EditorState {
    config: GameConfig,
    config_path: PathBuf,
    available_models: Vec<String>,
    tool: EditorToolMode,
    inspector_tab: InspectorTab,
    selected: Option<SelectionKey>,
    dragging_selected: bool,
    drag_offset_xz: Vec2,
    grid_snap: f32, // 0.0 = off, 1.0, 2.0, 5.0
    show_grid: bool,
    show_lanes: bool,
    show_ranges: bool,
    show_colliders: bool,
    show_canyon_overlay: bool,
    dirty: bool,
    status_message: String,
    status_is_error: bool,
    needs_scene_rebuild: bool,
    needs_canyon_rebuild: bool,
    needs_lanes_rebuild: bool,
    undo_stack: Vec<GameConfig>,
    redo_stack: Vec<GameConfig>,
    foam_texture: Option<Handle<Image>>,
    active_input: Option<(NumericFieldId, String, bool)>,
    input_consumed_keys_this_frame: bool,
}

impl EditorState {
    fn new(config: GameConfig, config_path: PathBuf, available_models: Vec<String>) -> Self {
        Self {
            config,
            config_path,
            available_models,
            tool: EditorToolMode::Select,
            inspector_tab: InspectorTab::Object,
            selected: None,
            dragging_selected: false,
            drag_offset_xz: Vec2::ZERO,
            grid_snap: 0.0,
            show_grid: true,
            show_lanes: true,
            show_ranges: true,
            show_colliders: true,
            show_canyon_overlay: true,
            dirty: false,
            status_message: "Ready — Left-click to select/drag, Right-drag to orbit, WASD to pan, Ctrl+S to save.".to_string(),
            status_is_error: false,
            needs_scene_rebuild: false,
            needs_canyon_rebuild: false,
            needs_lanes_rebuild: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            foam_texture: None,
            active_input: None,
            input_consumed_keys_this_frame: false,
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 64 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.config.clone());
        self.redo_stack.clear();
        self.dirty = true;
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.config.clone());
            self.config = prev;
            self.selected = None;
            self.needs_scene_rebuild = true;
            self.dirty = true;
            self.set_status("Undo applied.", false);
        } else {
            self.set_status("Nothing to undo.", false);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.config.clone());
            self.config = next;
            self.selected = None;
            self.needs_scene_rebuild = true;
            self.dirty = true;
            self.set_status("Redo applied.", false);
        } else {
            self.set_status("Nothing to redo.", false);
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_message = msg.into();
        self.status_is_error = is_error;
    }

    fn snap_val(&self, v: f32) -> f32 {
        if self.grid_snap > 0.0 {
            (v / self.grid_snap).round() * self.grid_snap
        } else {
            (v * 100.0).round() / 100.0
        }
    }

    fn collect_all_ids(&self) -> HashSet<String> {
        let mut s = HashSet::new();
        for x in &self.config.map.terrains { s.insert(x.id.clone()); }
        for x in &self.config.map.waterfalls { s.insert(x.id.clone()); }
        for x in &self.config.map.ponds { s.insert(x.id.clone()); }
        for x in &self.config.map.swing_points { s.insert(x.id.clone()); }
        for x in &self.config.map.fountains { s.insert(x.id.clone()); }
        for x in &self.config.map.ancients { s.insert(x.id.clone()); }
        for x in &self.config.map.turrets { s.insert(x.id.clone()); }
        for x in &self.config.map.barracks { s.insert(x.id.clone()); }
        for x in &self.config.map.mountains { s.insert(x.id.clone()); }
        for x in &self.config.map.trees { s.insert(x.id.clone()); }
        for x in &self.config.map.lanes { s.insert(x.id.clone()); }
        for x in &self.config.map.elevation_zones { s.insert(x.id.clone()); }
        for x in &self.config.map.custom_stairs { s.insert(x.id.clone()); }
        s.insert(self.config.map.roshan_pit.id.clone());
        for x in &self.config.obstacles { s.insert(x.id.clone()); }
        for x in &self.config.neutral_camps.camps { s.insert(x.id.clone()); }
        s
    }

    fn next_unique_id(&self, prefix: &str) -> String {
        let used = self.collect_all_ids();
        let mut n = 1usize;
        loop {
            let cand = format!("{}_{}", prefix, n);
            if !used.contains(&cand) {
                return cand;
            }
            n += 1;
        }
    }
}

#[derive(Component)]
struct EditorCamera {
    focus: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(Component)]
struct EditorMapEntity {
    key: SelectionKey,
    pick_radius: f32,
    pick_height: f32,
}

#[derive(Component)]
struct EditorCanyonTerrainMesh;

#[derive(Component)]
struct EditorCanyonRiverMesh;

#[derive(Component)]
struct EditorLaneRoadMesh;

#[derive(Component)]
struct EditorSceneRoot;

#[derive(Component)]
struct EditorUiPanel;

#[derive(Component)]
struct EditorStatusText;

#[derive(Component)]
struct EditorInspectorText;

#[derive(Component)]
struct EditorHeaderText;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NumericFieldId {
    PosX,
    PosY,
    PosZ,
    Yaw,
    Pitch,
    ScaleUniform,
    ScaleY,
    ColX,
    ColY,
    ColZ,
    ColOffX,
    ColOffY,
    ColOffZ,
    CanyonWidth,
    CanyonBasin,
    CanyonMeander,
    CanyonWaterY,
    RoshanEntAngle,
    RoshanEntHalfAngle,
    RoshanFloorThick,
    RoshanClimbDist,
}

#[derive(Component)]
struct RoshanPitControlsSection;

#[derive(Component, Clone, Copy)]
struct EditorNumericField(NumericFieldId);

#[derive(Component, Clone, Copy)]
struct EditorNumericFieldText(NumericFieldId);

#[derive(Component, Clone, Copy)]
enum EditorButtonAction {
    SetTool(EditorToolMode),
    SetTab(InspectorTab),
    CycleGridSnap,
    ToggleGrid,
    ToggleLanes,
    ToggleRanges,
    ToggleColliders,
    #[allow(dead_code)]
    ToggleCanyonOverlay,
    CameraPreset(u8),
    Undo,
    Redo,
    SaveConfig,
    AlignCanyonMountains,
    // Selected Object Transform Adjustments
    AdjustPos(u8, f32),   // 0=X, 1=Y, 2=Z
    AdjustRot(u8, f32),   // 0=Pitch, 1=Yaw, 2=Roll
    AdjustScale(u8, f32), // 0=X, 1=Y, 2=Z, 3=Uniform
    AdjustColSize(u8, f32), // 0=X/RadX, 1=Y/Depth, 2=Z/RadZ
    AdjustColOffset(u8, f32), // 0=OffX, 1=OffY, 2=OffZ (moves collider without moving 3D model!)
    SnapToGround,
    CycleModel(i32),
    ToggleBoolProp, // climbable / can_vault / tree_size
    DuplicateSelected,
    MirrorSelectedX,
    DeleteSelected,
    // Elevation Polygon Editing
    AddPolygonVertex,
    RemovePolygonVertex,
    ConvertPolygonShape(usize),
    // Canyon Live Adjustments
    AdjustCanyon(u8, f32), // 0=water_y, 1=floor_depth, 2=base_half_width, 3=center_basin_boost, 4=meander_amplitude
    AdjustRoshanPit(u8, f32), // 0=entrance_angle_deg, 1=entrance_half_angle_deg, 2=floor_thickness, 3=climb_enter_distance
}

// -----------------------------------------------------------------------------
// Scene Setup & Spawning
// -----------------------------------------------------------------------------

fn bake_editor_foam_texture() -> Image {
    let w = 64usize;
    let h = 64usize;
    let mut data = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32 * PI * 2.0;
            let fy = y as f32 / h as f32 * PI * 2.0;
            let v = ((fx * 3.0).sin() * (fy * 3.0).cos() * 0.5 + 0.5)
                * 0.65
                + ((fx * 7.0 + fy * 5.0).sin() * 0.5 + 0.5) * 0.35;
            let b = (v.clamp(0.0, 1.0) * 255.0) as u8;
            let idx = (y * w + x) * 4;
            data[idx] = b;
            data[idx + 1] = b;
            data[idx + 2] = b;
            data[idx + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

fn setup_editor_scene(
    mut commands: Commands,
    mut state: ResMut<EditorState>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_materials: ResMut<Assets<WaterSurfaceMaterial>>,
    mut pond_materials: ResMut<Assets<PondWaterMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let foam_handle = images.add(bake_editor_foam_texture());
    state.foam_texture = Some(foam_handle);

    // Camera
    let cam = EditorCamera {
        focus: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.92,
        distance: 130.0,
    };
    let cam_tf = compute_camera_transform(&cam);
    commands.spawn((
        Camera3d::default(),
        Hdr,
        Bloom::NATURAL,
        cam_tf,
        cam,
    ));

    // Lighting (matches game config)
    let lp = state.config.lighting.directional_pos;
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.88),
            illuminance: state.config.lighting.directional_illuminance,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(lp.0, lp.1, lp.2).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 1.0,
            maximum_distance: 320.0,
            first_cascade_far_bound: 45.0,
            overlap_proportion: 0.2,
        }
        .build(),
    ));

    let amb = state.config.lighting.ambient_color_rgb;
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(amb.0, amb.1, amb.2),
        brightness: state.config.lighting.ambient_brightness,
        affects_lightmapped_meshes: true,
    });

    spawn_entire_map_scene(
        &mut commands,
        &state,
        &asset_server,
        &mut meshes,
        &mut materials,
        &mut water_materials,
        &mut pond_materials,
    );
}

fn spawn_glb_or_fallback_ex(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    model_path: &str,
    tf: Transform,
    child_y_offset: f32,
    fallback_mesh: Mesh,
    fallback_color: Color,
    key: SelectionKey,
    pick_radius: f32,
    pick_height: f32,
) {
    let mut ec = commands.spawn((
        EditorSceneRoot,
        EditorMapEntity {
            key,
            pick_radius,
            pick_height,
        },
        tf,
        Visibility::Visible,
    ));
    if custom_glb_exists(model_path) {
        let handle = asset_server.load(format!("{}#Scene0", model_path));
        ec.with_children(|p| {
            p.spawn((
                WorldAssetRoot(handle),
                Transform::from_xyz(0.0, child_y_offset, 0.0),
                Visibility::Visible,
            ));
        });
    } else {
        ec.insert((
            Mesh3d(meshes.add(fallback_mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: fallback_color,
                perceptual_roughness: 0.82,
                ..default()
            })),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_glb_or_fallback(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    model_path: &str,
    tf: Transform,
    fallback_mesh: Mesh,
    fallback_color: Color,
    key: SelectionKey,
    pick_radius: f32,
    pick_height: f32,
) {
    spawn_glb_or_fallback_ex(
        commands,
        asset_server,
        meshes,
        materials,
        model_path,
        tf,
        0.0,
        fallback_mesh,
        fallback_color,
        key,
        pick_radius,
        pick_height,
    );
}

/// پس از یکسان‌سازی کامل سورس بازی و ادیتور، تمام آبجکت‌ها دقیقاً از model_transform خام استفاده می‌کنند
fn game_synced_fountain_tf(ft: &moba_shared::FountainDef) -> Transform {
    ft.model_transform.to_transform()
}

fn game_synced_ancient_tf(anc: &moba_shared::AncientDef) -> Transform {
    anc.model_transform.to_transform()
}

fn game_synced_turret_tf(t: &TurretDef) -> Transform {
    t.model_transform.to_transform()
}

fn game_synced_barracks_tf(b: &moba_shared::BarracksDef) -> Transform {
    b.model_transform.to_transform()
}

fn game_synced_tree_tf(tr: &TreeDef) -> Transform {
    tr.model_transform.to_transform()
}

fn spawn_entire_map_scene(
    commands: &mut Commands,
    state: &EditorState,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    water_materials: &mut Assets<WaterSurfaceMaterial>,
    pond_materials: &mut Assets<PondWaterMaterial>,
) {
    let cfg = &state.config;

    // 1. Deep background plane
    let g_c = cfg.lighting.ground_color_rgb;
    commands.spawn((
        EditorSceneRoot,
        Mesh3d(meshes.add(
            Plane3d::default()
                .mesh()
                .size(cfg.map.map_dimensions.0 * 1.35, cfg.map.map_dimensions.1 * 1.35),
        )),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(g_c.0, g_c.1, g_c.2),
            perceptual_roughness: cfg.lighting.ground_roughness,
            ..default()
        })),
        Transform::from_xyz(0.0, cfg.lighting.ground_y, 0.0),
    ));

    // 2. Terrains & Canyon
    for (idx, plat) in cfg.map.terrains.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Terrain,
            index: idx,
            sub_index: 0,
        };
        if plat.id == "terrain_center_mid_strip" {
            spawn_canyon_meshes(commands, state, plat.size, plat.model_transform.location.1, plat.roughness, meshes, materials, water_materials);
        } else {
            let size = Vec3::new(plat.size.0, plat.size.1, plat.size.2);
            let c = plat.color_rgb;
            spawn_glb_or_fallback(
                commands,
                asset_server,
                meshes,
                materials,
                &plat.model_path,
                plat.model_transform.to_transform(),
                Cuboid::new(size.x, size.y, size.z).into(),
                Color::srgb(c.0, c.1, c.2),
                key,
                size.x.min(size.z) * 0.25,
                size.y,
            );
        }
    }

    // 3. Center bridge
    {
        let br = &cfg.map.center_bridge;
        let mut ec = commands.spawn((
            EditorSceneRoot,
            br.model_transform.to_transform(),
            Visibility::Visible,
        ));
        if custom_glb_exists(&br.model_path) {
            let h = asset_server.load(format!("{}#Scene0", br.model_path));
            ec.with_children(|p| {
                p.spawn((WorldAssetRoot(h), Transform::IDENTITY, Visibility::Visible));
            });
        } else {
            let ac = br.accent_color_rgb;
            ec.insert((
                Mesh3d(meshes.add(Cylinder::new(br.outer_radius, br.deck_thickness))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(br.color_rgb.0, br.color_rgb.1, br.color_rgb.2),
                    perceptual_roughness: br.roughness,
                    ..default()
                })),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(meshes.add(Torus::new(5.0, 5.8))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::srgb(ac.0, ac.1, ac.2),
                        perceptual_roughness: 0.65,
                        ..default()
                    })),
                    Transform::from_xyz(0.0, br.deck_thickness * 0.5 + 0.08, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Torus::new(11.5, 12.2))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::srgb(0.25, 0.72, 0.75),
                        perceptual_roughness: 0.55,
                        ..default()
                    })),
                    Transform::from_xyz(0.0, br.deck_thickness * 0.5 + 0.06, 0.0),
                ));
            });
        }
    }

    // 4. Roshan pit
    if cfg.map.roshan_pit.enabled {
        let rp = &cfg.map.roshan_pit;
        let key = SelectionKey {
            category: EditorCategory::RoshanPit,
            index: 0,
            sub_index: 0,
        };
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &rp.model_path,
            rp.model_transform.to_transform(),
            Cylinder::new(rp.outer_radius, rp.wall_height).into(),
            Color::srgb(rp.color_rgb.0, rp.color_rgb.1, rp.color_rgb.2),
            key,
            rp.outer_radius.max(6.0),
            rp.wall_height.max(4.0),
        );
    }

    // 5. Waterfalls
    for (idx, wf) in cfg.map.waterfalls.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Waterfall,
            index: idx,
            sub_index: 0,
        };
        let wf_mesh = build_curved_waterfall_mesh();
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &wf.model_path,
            wf.model_transform.to_transform(),
            wf_mesh,
            Color::srgba(wf.water_color_rgb.0, wf.water_color_rgb.1, wf.water_color_rgb.2, 0.85),
            key,
            (wf.size.0 * 0.35).clamp(3.0, 14.0),
            wf.size.1 * 0.5,
        );
    }

    // 5b. Realistic WESL Ponds
    if !cfg.map.ponds.is_empty() {
        let pond_mesh = meshes.add(build_pond_disc_mesh());
        for (idx, pond) in cfg.map.ponds.iter().enumerate() {
            let key = SelectionKey {
                category: EditorCategory::Pond,
                index: idx,
                sub_index: 0,
            };
            let mut tf = pond.model_transform.to_transform();
            tf.translation.y += 0.08;
            tf.scale = Vec3::new(
                pond.radius_x * tf.scale.x.abs(),
                1.0,
                pond.radius_z * tf.scale.z.abs(),
            );
            let mat = pond_materials.add(PondWaterMaterial {
                uniforms: PondWaterUniforms {
                    deep_color: Vec4::new(pond.deep_color_rgb.0, pond.deep_color_rgb.1, pond.deep_color_rgb.2, 0.94),
                    shallow_color: Vec4::new(pond.shallow_color_rgb.0, pond.shallow_color_rgb.1, pond.shallow_color_rgb.2, pond.lily_density),
                    rim_color: Vec4::new(pond.rim_color_rgb.0, pond.rim_color_rgb.1, pond.rim_color_rgb.2, pond.koi_count as f32),
                    params: Vec4::new(0.0, pond.ripple_speed, pond.radius_x, pond.radius_z),
                },
            });
            commands.spawn((
                EditorSceneRoot,
                EditorMapEntity {
                    key,
                    pick_radius: pond.radius_x.max(pond.radius_z).clamp(4.0, 22.0),
                    pick_height: 2.0,
                },
                Mesh3d(pond_mesh.clone()),
                MeshMaterial3d(mat),
                tf,
                Visibility::Visible,
                NotShadowCaster,
            ));
        }
    }

    // 6. Fountains
    for (idx, ft) in cfg.map.fountains.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Fountain,
            index: idx,
            sub_index: 0,
        };
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &ft.model_path,
            game_synced_fountain_tf(ft),
            Cylinder::new(ft.outer_radius, ft.rim_height).into(),
            Color::srgb(ft.stone_color_rgb.0, ft.stone_color_rgb.1, ft.stone_color_rgb.2),
            key,
            ft.outer_radius.max(4.0),
            ft.rim_height.max(3.0),
        );
    }

    // 7. Ancients
    for (idx, anc) in cfg.map.ancients.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Ancient,
            index: idx,
            sub_index: 0,
        };
        spawn_glb_or_fallback_ex(
            commands,
            asset_server,
            meshes,
            materials,
            &anc.model_path,
            game_synced_ancient_tf(anc),
            0.0,
            Cylinder::new(anc.core_radius, anc.core_height).into(),
            Color::srgb(anc.color_rgb.0, anc.color_rgb.1, anc.color_rgb.2),
            key,
            6.5,
            8.0,
        );
    }

    // 8. Turrets
    for (idx, t) in cfg.map.turrets.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Turret,
            index: idx,
            sub_index: 0,
        };
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &t.model_path,
            game_synced_turret_tf(t),
            Cylinder::new(2.0, 6.0).into(),
            Color::srgb(t.color_rgb.0, t.color_rgb.1, t.color_rgb.2),
            key,
            3.5,
            7.0,
        );
    }

    // 9. Barracks
    for (idx, b) in cfg.map.barracks.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Barracks,
            index: idx,
            sub_index: 0,
        };
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &b.model_path,
            game_synced_barracks_tf(b),
            Cuboid::new(4.5, 4.0, 4.5).into(),
            Color::srgb(b.color_rgb.0, b.color_rgb.1, b.color_rgb.2),
            key,
            4.2,
            5.0,
        );
    }

    // 10. Mountains
    for (idx, m) in cfg.map.mountains.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Mountain,
            index: idx,
            sub_index: 0,
        };
        let r = (m.model_transform.scale.0.abs() * 0.42).clamp(3.0, 12.0);
        let h = (m.model_transform.scale.1.abs() * 0.65).clamp(4.0, 18.0);
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &m.model_path,
            m.model_transform.to_transform(),
            Cone::new(r, h).into(),
            Color::srgb(m.color_rgb.0, m.color_rgb.1, m.color_rgb.2),
            key,
            r,
            h,
        );
    }

    // 11. Trees
    for (idx, tr) in cfg.map.trees.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Tree,
            index: idx,
            sub_index: 0,
        };
        let r = (tr.canopy_radius.max(2.2) * (tr.model_transform.scale.0.abs() / 6.0).clamp(0.7, 2.5)).clamp(2.2, 6.0);
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &tr.model_path,
            game_synced_tree_tf(tr),
            Cylinder::new(tr.trunk_radius, tr.trunk_height).into(),
            Color::srgb(tr.canopy_color_rgb.0, tr.canopy_color_rgb.1, tr.canopy_color_rgb.2),
            key,
            r,
            7.0,
        );
    }

    // 12. Obstacles (walls, sandbags, shops, ropes)
    for (idx, ob) in cfg.obstacles.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::Obstacle,
            index: idx,
            sub_index: 0,
        };
        let sx = (ob.size.0 * ob.model_transform.scale.0.abs()).max(1.5);
        let sy = (ob.size.1 * ob.model_transform.scale.1.abs()).max(1.5);
        let sz = (ob.size.2 * ob.model_transform.scale.2.abs()).max(1.5);
        spawn_glb_or_fallback(
            commands,
            asset_server,
            meshes,
            materials,
            &ob.model_path,
            ob.model_transform.to_transform(),
            Cuboid::new(sx, sy, sz).into(),
            Color::srgb(ob.color_rgb.0, ob.color_rgb.1, ob.color_rgb.2),
            key,
            (sx.max(sz) * 0.45).clamp(2.0, 9.0),
            sy.clamp(2.0, 8.0),
        );
    }

    // 13. Neutral Camps (visual marker pillar)
    for (idx, camp) in cfg.neutral_camps.camps.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::NeutralCamp,
            index: idx,
            sub_index: 0,
        };
        let col = match camp.team_side {
            TeamId::Dawn => Color::srgb(0.25, 0.90, 0.55),
            TeamId::Dusk => Color::srgb(0.95, 0.32, 0.28),
            TeamId::Neutral => Color::srgb(0.98, 0.78, 0.24),
        };
        commands.spawn((
            EditorSceneRoot,
            EditorMapEntity {
                key,
                pick_radius: 3.2,
                pick_height: 4.5,
            },
            Mesh3d(meshes.add(Sphere::new(1.8))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: col,
                emissive: LinearRgba::from(col) * 2.2,
                ..default()
            })),
            Transform::from_xyz(camp.center.0, camp.center.1 + 1.8, camp.center.2),
        ));
    }

    // 14. Swing points (pulley marker)
    for (idx, sp) in cfg.map.swing_points.iter().enumerate() {
        let key = SelectionKey {
            category: EditorCategory::SwingPoint,
            index: idx,
            sub_index: 0,
        };
        commands.spawn((
            EditorSceneRoot,
            EditorMapEntity {
                key,
                pick_radius: 3.0,
                pick_height: 3.0,
            },
            Mesh3d(meshes.add(Sphere::new(1.4))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(0.20, 0.96, 0.88),
                emissive: LinearRgba::new(0.4, 3.0, 2.8, 1.0),
                ..default()
            })),
            Transform::from_xyz(sp.pulley_pos.0, sp.pulley_pos.1, sp.pulley_pos.2),
        ));
    }

    // 14-b. Ramps (if any)
    for ramp in &cfg.map.ramps {
        let size = Vec3::new(ramp.size.0, ramp.size.1, ramp.size.2);
        let c = ramp.color_rgb;
        let mut rc = commands.spawn((
            EditorSceneRoot,
            ramp.model_transform.to_transform(),
            Visibility::Visible,
        ));
        if custom_glb_exists(&ramp.model_path) {
            let h = asset_server.load(format!("{}#Scene0", ramp.model_path));
            rc.with_children(|p| {
                p.spawn((WorldAssetRoot(h), Transform::IDENTITY, Visibility::Visible));
            });
        } else {
            rc.insert((
                Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(c.0, c.1, c.2),
                    perceptual_roughness: ramp.roughness,
                    ..default()
                })),
            ));
        }
    }

    // 15. Lane road segments & bridge decks (matching main.rs 1-to-1)
    spawn_lane_road_meshes(commands, cfg, meshes, materials);

    // 15-b. Lane entrance stairs & lane waypoints
    for (lidx, lane) in cfg.map.lanes.iter().enumerate() {
        for (side_idx, stair) in [&lane.dawn_entrance_stair, &lane.dusk_entrance_stair]
            .iter()
            .enumerate()
        {
            let key = SelectionKey {
                category: EditorCategory::EntranceStair,
                index: lidx,
                sub_index: side_idx,
            };
            spawn_glb_or_fallback(
                commands,
                asset_server,
                meshes,
                materials,
                &stair.model_path,
                stair.model_transform.to_transform(),
                Cuboid::new(6.0, 2.0, 8.0).into(),
                Color::srgb(0.55, 0.52, 0.46),
                key,
                5.5,
                3.5,
            );
        }

        let wp_col = match lane.lane {
            LaneId::Top => Color::srgb(0.32, 0.78, 1.0),
            LaneId::Mid => Color::srgb(1.0, 0.84, 0.25),
            LaneId::Bot => Color::srgb(0.88, 0.42, 1.0),
        };
        for (widx, wp) in lane.waypoints.iter().enumerate() {
            let key = SelectionKey {
                category: EditorCategory::LaneWaypoint,
                index: lidx,
                sub_index: widx,
            };
            commands.spawn((
                EditorSceneRoot,
                EditorMapEntity {
                    key,
                    pick_radius: 2.8,
                    pick_height: 3.0,
                },
                Mesh3d(meshes.add(Cylinder::new(1.6, 0.8))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: wp_col,
                    emissive: LinearRgba::from(wp_col) * 1.6,
                    ..default()
                })),
                Transform::from_xyz(wp.0, wp.1 + 0.5, wp.2),
            ));
        }
    }

    // 14. Custom Elevation Zones (High Ground / Low Ground Polygons) + Draggable Vertex Handles
    for (zidx, zone) in cfg.map.elevation_zones.iter().enumerate() {
        if zone.vertices.len() < 3 {
            continue;
        }
        let zone_mesh = build_elevation_zone_mesh(zone, &cfg.map.canyon, &cfg.map.biome);
        commands.spawn((
            EditorSceneRoot,
            Mesh3d(meshes.add(zone_mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: zone.roughness,
                ..default()
            })),
            Transform::IDENTITY,
        ));
        let (cx, cz) = elevation_zone_centroid(&zone.vertices);
        let center_col = if zone.elevation >= 0.0 {
            Color::srgb(0.22, 0.92, 0.45)
        } else {
            Color::srgb(0.95, 0.48, 0.18)
        };
        commands.spawn((
            EditorSceneRoot,
            EditorMapEntity {
                key: SelectionKey { category: EditorCategory::ElevationZone, index: zidx, sub_index: 0 },
                pick_radius: 4.0,
                pick_height: 2.5,
            },
            Mesh3d(meshes.add(Sphere::new(1.5))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: center_col,
                emissive: LinearRgba::from(center_col) * 1.4,
                ..default()
            })),
            Transform::from_xyz(cx, zone.elevation + 0.65, cz),
        ));
        for (vidx, &(vx, vz)) in zone.vertices.iter().enumerate() {
            let vcol = Color::srgb(0.28, 0.88, 1.0);
            commands.spawn((
                EditorSceneRoot,
                EditorMapEntity {
                    key: SelectionKey { category: EditorCategory::ElevationVertex, index: zidx, sub_index: vidx },
                    pick_radius: 2.2,
                    pick_height: 2.2,
                },
                Mesh3d(meshes.add(Sphere::new(0.85))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: vcol,
                    emissive: LinearRgba::from(vcol) * 1.8,
                    ..default()
                })),
                Transform::from_xyz(vx, zone.elevation + 0.5, vz),
            ));
        }
    }

    // 15. Custom Stairs (Walkable links between elevation levels)
    for (sidx, stair) in cfg.map.custom_stairs.iter().enumerate() {
        let tf = Transform::from_xyz(stair.position.0, stair.position.1, stair.position.2)
            .with_rotation(Quat::from_rotation_y(stair.yaw_deg.to_radians()));
        let pick_r = (stair.width.max(stair.length) * 0.55).max(2.5);
        let pick_h = stair.height.max(2.0);
        let key = SelectionKey { category: EditorCategory::CustomStair, index: sidx, sub_index: 0 };
        if custom_glb_exists(&stair.model_path) {
            let handle = asset_server.load(format!("{}#Scene0", stair.model_path));
            let child_tf = Transform {
                translation: Vec3::new(stair.model_offset.0, stair.model_offset.1, stair.model_offset.2),
                rotation: Quat::from_rotation_y(stair.model_yaw_offset_deg.to_radians()),
                scale: Vec3::new(
                    stair.model_scale.0.abs().max(0.01),
                    stair.model_scale.1.abs().max(0.01),
                    stair.model_scale.2.abs().max(0.01),
                ),
            };
            commands
                .spawn((
                    EditorSceneRoot,
                    EditorMapEntity {
                        key,
                        pick_radius: pick_r,
                        pick_height: pick_h,
                    },
                    tf,
                    Visibility::Visible,
                ))
                .with_children(|p| {
                    p.spawn((WorldAssetRoot(handle), child_tf, Visibility::Visible));
                });
        } else {
            let smesh = build_custom_stair_mesh(stair);
            spawn_glb_or_fallback(
                commands,
                asset_server,
                meshes,
                materials,
                "",
                tf,
                smesh,
                Color::WHITE,
                key,
                pick_r,
                pick_h,
            );
        }
    }
}

fn elevation_zone_centroid(verts: &[(f32, f32)]) -> (f32, f32) {
    if verts.is_empty() {
        return (0.0, 0.0);
    }
    let (sx, sz) = verts.iter().fold((0.0_f32, 0.0_f32), |acc, &(x, z)| (acc.0 + x, acc.1 + z));
    let n = verts.len() as f32;
    (sx / n, sz / n)
}

fn build_regular_polygon_xz(cx: f32, cz: f32, radius: f32, sides: usize) -> Vec<(f32, f32)> {
    let n = sides.max(3);
    let angle_offset = if n == 4 { PI * 0.25 } else { 0.0 };
    (0..n)
        .map(|i| {
            let a = angle_offset + (i as f32 / n as f32) * PI * 2.0;
            let x = ((cx + a.cos() * radius) * 100.0).round() / 100.0;
            let z = ((cz + a.sin() * radius) * 100.0).round() / 100.0;
            (x, z)
        })
        .collect()
}

fn spawn_canyon_meshes(
    commands: &mut Commands,
    state: &EditorState,
    plat_size: (f32, f32, f32),
    _plat_y: f32,
    roughness: f32,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    water_materials: &mut Assets<WaterSurfaceMaterial>,
) {
    let canyon = &state.config.map.canyon;
    let (terrain_mesh, river_mesh) = build_canyon_terrain_and_river_meshes(
        canyon,
        &state.config.map.biome,
        (plat_size.0, plat_size.2),
        &state.config.map.elevation_zones,
    );
    let wc = canyon.water_color_rgb;
    let fc = canyon.foam_color_rgb;
    let fdir = Vec2::new(canyon.flow_dir.0, canyon.flow_dir.1).normalize_or_zero();
    let foam_tex = state.foam_texture.clone().unwrap_or_default();
    let river_mat = water_materials.add(WaterSurfaceMaterial {
        uniforms: WaterUniforms {
            base_color: Vec4::new(wc.0, wc.1, wc.2, 0.90),
            foam_color: Vec4::new(fc.0, fc.1, fc.2, 1.0),
            flow_and_params: Vec4::new(fdir.x, fdir.y, 0.0, 3.0),
            camera_pos: Vec4::new(0.0, 60.0, 50.0, 0.22),
            player_ripple: Vec4::new(0.0, 0.0, 0.0, -1.0),
        },
        foam_tex,
    });
    commands.spawn((
        EditorSceneRoot,
        EditorCanyonTerrainMesh,
        Mesh3d(meshes.add(terrain_mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: roughness,
            ..default()
        })),
        // در main.rs مش دره به عنوان فرزند terrain_center_mid_strip (با y=-0.8) و آفست محلی +0.8 ساخته می‌شود
        // یعنی ارتفاع جهانی آن دقیقاً Y=0.0 است. در ادیتور چون ریشه (root) است باید Transform::IDENTITY باشد.
        Transform::IDENTITY,
    ));
    commands.spawn((
        EditorSceneRoot,
        EditorCanyonRiverMesh,
        Mesh3d(meshes.add(river_mesh)),
        MeshMaterial3d(river_mat),
        Transform::IDENTITY,
        Visibility::Visible,
        NotShadowCaster,
    ));
}


fn spawn_lane_road_meshes(
    commands: &mut Commands,
    cfg: &GameConfig,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for lane in &cfg.map.lanes {
        let lc = lane.color_rgb;
        let lane_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(lc.0, lc.1, lc.2),
            perceptual_roughness: lane.roughness,
            ..default()
        });
        let curb_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(lc.0 * 0.82, lc.1 * 0.82, lc.2 * 0.82),
            perceptual_roughness: 0.9,
            ..default()
        });
        let seg_count = lane.waypoints.len().saturating_sub(1);
        let last_seg_idx = seg_count.saturating_sub(1);

        for seg_idx in 0..seg_count {
            // سگمنت اول و آخر پله‌های ورودی پایگاه هستند که مدل GLB دارند
            if seg_idx == 0 || seg_idx == last_seg_idx {
                continue;
            }
            let a = lane.waypoints[seg_idx];
            let b = lane.waypoints[seg_idx + 1];
            let start = Vec3::new(a.0, a.1, a.2);
            let end = Vec3::new(b.0, b.1, b.2);
            let diff = end - start;
            let len_3d = diff.length();
            if len_3d <= 0.1 {
                continue;
            }
            let mid = (start + end) * 0.5;
            let dir = diff.normalize_or_zero();
            let rot = Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation;

            commands
                .spawn((
                    EditorSceneRoot,
                    EditorLaneRoadMesh,
                    Mesh3d(meshes.add(Cuboid::new(lane.width, lane.thickness, len_3d))),
                    MeshMaterial3d(lane_mat.clone()),
                    Transform {
                        translation: mid,
                        rotation: rot,
                        scale: Vec3::ONE,
                    },
                    Visibility::Visible,
                ))
                .with_children(|parent| {
                    // لبه‌های سنگی دو طرف جاده (Curbs) دقیقاً مشابه main.rs
                    for &side in &[-1.0_f32, 1.0_f32] {
                        parent.spawn((
                            Mesh3d(meshes.add(Cuboid::new(
                                0.45,
                                lane.thickness * 1.18,
                                len_3d,
                            ))),
                            MeshMaterial3d(curb_mat.clone()),
                            Transform::from_xyz(side * (lane.width * 0.5), 0.02, 0.0),
                        ));
                    }
                });
        }
    }
}

// -----------------------------------------------------------------------------
// UI Setup
// -----------------------------------------------------------------------------

fn spawn_btn(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: EditorButtonAction,
    bg: Color,
    border: Color,
    width_px: Option<f32>,
) {
    let mut node = Node {
        padding: UiRect::axes(px(8.0), px(5.0)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(px(1.2)),
        border_radius: BorderRadius::all(px(6.0)),
        ..default()
    };
    if let Some(w) = width_px {
        node.width = px(w);
    }
    parent
        .spawn((
            UiButton,
            Hovered::default(),
            action,
            node,
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn spawn_step_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    field_id: NumericFieldId,
    neg_big: EditorButtonAction,
    neg_sm: EditorButtonAction,
    pos_sm: EditorButtonAction,
    pos_big: EditorButtonAction,
    btn_bg: Color,
    btn_border: Color,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: px(3.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont { font_size: FontSize::Px(11.0), ..default() },
                TextColor(Color::srgb(0.75, 0.84, 0.96)),
                Node { width: px(58.0), ..default() },
            ));
            spawn_btn(row, "--", neg_big, btn_bg, btn_border, Some(34.0));
            spawn_btn(row, "-", neg_sm, btn_bg, btn_border, Some(30.0));
            row.spawn((
                UiButton,
                Hovered::default(),
                EditorNumericField(field_id),
                Node {
                    width: px(92.0),
                    padding: UiRect::axes(px(5.0), px(4.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(1.2)),
                    border_radius: BorderRadius::all(px(5.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.96)),
                BorderColor::all(Color::srgba(0.32, 0.48, 0.68, 0.78)),
            ))
            .with_children(|inp| {
                inp.spawn((
                    EditorNumericFieldText(field_id),
                    Text::new("--"),
                    TextFont {
                        font_size: FontSize::Px(11.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.96, 1.0)),
                ));
            });
            spawn_btn(row, "+", pos_sm, btn_bg, btn_border, Some(30.0));
            spawn_btn(row, "++", pos_big, btn_bg, btn_border, Some(34.0));
        });
}

fn setup_editor_ui(mut commands: Commands) {
    let panel_bg = Color::srgba(0.06, 0.08, 0.12, 0.90);
    let panel_border = Color::srgba(0.28, 0.42, 0.62, 0.65);
    let btn_bg = Color::srgba(0.12, 0.17, 0.25, 0.92);
    let btn_border = Color::srgba(0.36, 0.56, 0.80, 0.72);
    let save_bg = Color::srgba(0.10, 0.42, 0.24, 0.95);
    let save_border = Color::srgba(0.28, 0.92, 0.56, 0.90);
    let danger_bg = Color::srgba(0.42, 0.10, 0.12, 0.95);
    let danger_border = Color::srgba(0.95, 0.35, 0.38, 0.85);

    // 1. TOP TOOLBAR
    commands
        .spawn((
            EditorUiPanel,
            Hovered::default(),
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                top: px(8.0),
                left: px(8.0),
                right: px(8.0),
                padding: UiRect::axes(px(10.0), px(7.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: px(8.0),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(9.0)),
                ..default()
            },
            BackgroundColor(panel_bg),
            BorderColor::all(panel_border),
        ))
        .with_children(|bar| {
            // Left: Tools
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(5.0),
                ..default()
            })
            .with_children(|g| {
                for mode in [
                    EditorToolMode::Select,
                    EditorToolMode::PlaceTree,
                    EditorToolMode::PlaceMountain,
                    EditorToolMode::PlaceObstacle,
                    EditorToolMode::PlaceWaterfall,
                    EditorToolMode::PlacePond,
                    EditorToolMode::PlaceCamp,
                    EditorToolMode::PlaceTurret,
                    EditorToolMode::PlaceElevationHigh,
                    EditorToolMode::PlaceElevationLow,
                    EditorToolMode::PlaceStair,
                ] {
                    spawn_btn(g, mode.label(), EditorButtonAction::SetTool(mode), btn_bg, btn_border, None);
                }
            });

            // Center: Overlays & Camera presets
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(5.0),
                ..default()
            })
            .with_children(|g| {
                spawn_btn(g, "SNAP", EditorButtonAction::CycleGridSnap, btn_bg, btn_border, None);
                spawn_btn(g, "GRID", EditorButtonAction::ToggleGrid, btn_bg, btn_border, None);
                spawn_btn(g, "LANES", EditorButtonAction::ToggleLanes, btn_bg, btn_border, None);
                spawn_btn(g, "RANGES", EditorButtonAction::ToggleRanges, btn_bg, btn_border, None);
                spawn_btn(g, "COLLIDERS", EditorButtonAction::ToggleColliders, btn_bg, btn_border, None);
                spawn_btn(g, "ISO", EditorButtonAction::CameraPreset(1), btn_bg, btn_border, None);
                spawn_btn(g, "TOP", EditorButtonAction::CameraPreset(2), btn_bg, btn_border, None);
                spawn_btn(g, "DAWN", EditorButtonAction::CameraPreset(3), btn_bg, btn_border, None);
                spawn_btn(g, "DUSK", EditorButtonAction::CameraPreset(4), btn_bg, btn_border, None);
            });

            // Right: Undo / Redo / Align / Save
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(5.0),
                ..default()
            })
            .with_children(|g| {
                spawn_btn(g, "UNDO", EditorButtonAction::Undo, btn_bg, btn_border, None);
                spawn_btn(g, "REDO", EditorButtonAction::Redo, btn_bg, btn_border, None);
                spawn_btn(g, "ALIGN RIM", EditorButtonAction::AlignCanyonMountains, btn_bg, btn_border, None);
                spawn_btn(g, "SAVE (Ctrl+S)", EditorButtonAction::SaveConfig, save_bg, save_border, None);
            });
        });

    // 2. RIGHT INSPECTOR PANEL
    commands
        .spawn((
            EditorUiPanel,
            Hovered::default(),
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                top: px(56.0),
                bottom: px(46.0),
                right: px(8.0),
                width: px(376.0),
                padding: UiRect::all(px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6.0),
                overflow: Overflow::scroll_y(),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(9.0)),
                ..default()
            },
            BackgroundColor(panel_bg),
            BorderColor::all(panel_border),
        ))
        .with_children(|panel| {
            // Tabs
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(6.0),
                    ..default()
                })
                .with_children(|tabs| {
                    spawn_btn(tabs, "OBJECT INSPECTOR", EditorButtonAction::SetTab(InspectorTab::Object), btn_bg, btn_border, Some(174.0));
                    spawn_btn(tabs, "CANYON / RIVER", EditorButtonAction::SetTab(InspectorTab::Canyon), btn_bg, btn_border, Some(174.0));
                });

            panel.spawn((
                EditorHeaderText,
                Text::new("No object selected"),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.98, 0.85, 0.35)),
            ));

            panel.spawn((
                EditorInspectorText,
                Text::new("Click any object in the 3D viewport to inspect & edit."),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.90, 0.96)),
            ));



            spawn_step_row(panel, "Pos X", NumericFieldId::PosX, EditorButtonAction::AdjustPos(0, -5.0), EditorButtonAction::AdjustPos(0, -0.5), EditorButtonAction::AdjustPos(0, 0.5), EditorButtonAction::AdjustPos(0, 5.0), btn_bg, btn_border);
            spawn_step_row(panel, "Pos Y", NumericFieldId::PosY, EditorButtonAction::AdjustPos(1, -2.0), EditorButtonAction::AdjustPos(1, -0.25), EditorButtonAction::AdjustPos(1, 0.25), EditorButtonAction::AdjustPos(1, 2.0), btn_bg, btn_border);
            spawn_step_row(panel, "Pos Z", NumericFieldId::PosZ, EditorButtonAction::AdjustPos(2, -5.0), EditorButtonAction::AdjustPos(2, -0.5), EditorButtonAction::AdjustPos(2, 0.5), EditorButtonAction::AdjustPos(2, 5.0), btn_bg, btn_border);
            spawn_step_row(panel, "Yaw", NumericFieldId::Yaw, EditorButtonAction::AdjustRot(1, -45.0), EditorButtonAction::AdjustRot(1, -5.0), EditorButtonAction::AdjustRot(1, 5.0), EditorButtonAction::AdjustRot(1, 45.0), btn_bg, btn_border);
            spawn_step_row(panel, "Pitch", NumericFieldId::Pitch, EditorButtonAction::AdjustRot(0, -15.0), EditorButtonAction::AdjustRot(0, -2.0), EditorButtonAction::AdjustRot(0, 2.0), EditorButtonAction::AdjustRot(0, 15.0), btn_bg, btn_border);
            spawn_step_row(panel, "Scale", NumericFieldId::ScaleUniform, EditorButtonAction::AdjustScale(3, -1.0), EditorButtonAction::AdjustScale(3, -0.2), EditorButtonAction::AdjustScale(3, 0.2), EditorButtonAction::AdjustScale(3, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "Scale Y", NumericFieldId::ScaleY, EditorButtonAction::AdjustScale(1, -1.0), EditorButtonAction::AdjustScale(1, -0.2), EditorButtonAction::AdjustScale(1, 0.2), EditorButtonAction::AdjustScale(1, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "Col X", NumericFieldId::ColX, EditorButtonAction::AdjustColSize(0, -1.0), EditorButtonAction::AdjustColSize(0, -0.1), EditorButtonAction::AdjustColSize(0, 0.1), EditorButtonAction::AdjustColSize(0, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "Col Y", NumericFieldId::ColY, EditorButtonAction::AdjustColSize(1, -1.0), EditorButtonAction::AdjustColSize(1, -0.1), EditorButtonAction::AdjustColSize(1, 0.1), EditorButtonAction::AdjustColSize(1, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "Col Z", NumericFieldId::ColZ, EditorButtonAction::AdjustColSize(2, -1.0), EditorButtonAction::AdjustColSize(2, -0.1), EditorButtonAction::AdjustColSize(2, 0.1), EditorButtonAction::AdjustColSize(2, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "ColOff X", NumericFieldId::ColOffX, EditorButtonAction::AdjustColOffset(0, -1.0), EditorButtonAction::AdjustColOffset(0, -0.1), EditorButtonAction::AdjustColOffset(0, 0.1), EditorButtonAction::AdjustColOffset(0, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "ColOff Y", NumericFieldId::ColOffY, EditorButtonAction::AdjustColOffset(1, -1.0), EditorButtonAction::AdjustColOffset(1, -0.1), EditorButtonAction::AdjustColOffset(1, 0.1), EditorButtonAction::AdjustColOffset(1, 1.0), btn_bg, btn_border);
            spawn_step_row(panel, "ColOff Z", NumericFieldId::ColOffZ, EditorButtonAction::AdjustColOffset(2, -1.0), EditorButtonAction::AdjustColOffset(2, -0.1), EditorButtonAction::AdjustColOffset(2, 0.1), EditorButtonAction::AdjustColOffset(2, 1.0), btn_bg, btn_border);

            // Roshan Pit Cylinder Controls (visible when RoshanPit is selected)
            panel
                .spawn((
                    RoshanPitControlsSection,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5.0),
                        padding: UiRect::all(px(6.0)),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.18, 0.12, 0.08, 0.72)),
                    BorderColor::all(Color::srgba(0.95, 0.56, 0.22, 0.65)),
                ))
                .with_children(|sec| {
                    sec.spawn((
                        Text::new("Roshan Pit Cylinder Controls:"),
                        TextFont { font_size: FontSize::Px(11.5), ..default() },
                        TextColor(Color::srgb(1.0, 0.68, 0.30)),
                    ));
                    spawn_step_row(sec, "Ent Angle", NumericFieldId::RoshanEntAngle, EditorButtonAction::AdjustRoshanPit(0, -15.0), EditorButtonAction::AdjustRoshanPit(0, -2.0), EditorButtonAction::AdjustRoshanPit(0, 2.0), EditorButtonAction::AdjustRoshanPit(0, 15.0), btn_bg, btn_border);
                    spawn_step_row(sec, "Ent Half", NumericFieldId::RoshanEntHalfAngle, EditorButtonAction::AdjustRoshanPit(1, -10.0), EditorButtonAction::AdjustRoshanPit(1, -1.0), EditorButtonAction::AdjustRoshanPit(1, 1.0), EditorButtonAction::AdjustRoshanPit(1, 10.0), btn_bg, btn_border);
                    spawn_step_row(sec, "Floor Thk", NumericFieldId::RoshanFloorThick, EditorButtonAction::AdjustRoshanPit(2, -1.0), EditorButtonAction::AdjustRoshanPit(2, -0.1), EditorButtonAction::AdjustRoshanPit(2, 0.1), EditorButtonAction::AdjustRoshanPit(2, 1.0), btn_bg, btn_border);
                    spawn_step_row(sec, "Climb Dst", NumericFieldId::RoshanClimbDist, EditorButtonAction::AdjustRoshanPit(3, -1.0), EditorButtonAction::AdjustRoshanPit(3, -0.2), EditorButtonAction::AdjustRoshanPit(3, 0.2), EditorButtonAction::AdjustRoshanPit(3, 1.0), btn_bg, btn_border);
                });

            // Model & Property Row
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(5.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(row, "< MODEL", EditorButtonAction::CycleModel(-1), btn_bg, btn_border, Some(112.0));
                    spawn_btn(row, "MODEL >", EditorButtonAction::CycleModel(1), btn_bg, btn_border, Some(112.0));
                    spawn_btn(row, "TOGGLE PROP", EditorButtonAction::ToggleBoolProp, btn_bg, btn_border, Some(120.0));
                });

            // Quick Actions Row
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(5.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(row, "DUP (Ctrl+D)", EditorButtonAction::DuplicateSelected, btn_bg, btn_border, Some(114.0));
                    spawn_btn(row, "MIRROR X (M)", EditorButtonAction::MirrorSelectedX, btn_bg, btn_border, Some(122.0));
                    spawn_btn(row, "Y=0", EditorButtonAction::SnapToGround, btn_bg, btn_border, Some(108.0));
                });

            // Elevation Polygon Row
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(4.0),
                    ..default()
                })
                .with_children(|row| {
                    spawn_btn(row, "+ VTX", EditorButtonAction::AddPolygonVertex, btn_bg, btn_border, Some(72.0));
                    spawn_btn(row, "- VTX", EditorButtonAction::RemovePolygonVertex, btn_bg, btn_border, Some(72.0));
                    spawn_btn(row, "RECT", EditorButtonAction::ConvertPolygonShape(4), btn_bg, btn_border, Some(64.0));
                    spawn_btn(row, "HEX", EditorButtonAction::ConvertPolygonShape(6), btn_bg, btn_border, Some(64.0));
                    spawn_btn(row, "OCT", EditorButtonAction::ConvertPolygonShape(8), btn_bg, btn_border, Some(64.0));
                });

            // Canyon Quick Controls
            panel.spawn((
                Text::new("Canyon Live Controls:"),
                TextFont { font_size: FontSize::Px(11.5), ..default() },
                TextColor(Color::srgb(0.42, 0.85, 0.98)),
            ));
            spawn_step_row(panel, "Width", NumericFieldId::CanyonWidth, EditorButtonAction::AdjustCanyon(2, -2.0), EditorButtonAction::AdjustCanyon(2, -0.5), EditorButtonAction::AdjustCanyon(2, 0.5), EditorButtonAction::AdjustCanyon(2, 2.0), btn_bg, btn_border);
            spawn_step_row(panel, "Basin", NumericFieldId::CanyonBasin, EditorButtonAction::AdjustCanyon(3, -4.0), EditorButtonAction::AdjustCanyon(3, -1.0), EditorButtonAction::AdjustCanyon(3, 1.0), EditorButtonAction::AdjustCanyon(3, 4.0), btn_bg, btn_border);
            spawn_step_row(panel, "Meander", NumericFieldId::CanyonMeander, EditorButtonAction::AdjustCanyon(4, -3.0), EditorButtonAction::AdjustCanyon(4, -0.5), EditorButtonAction::AdjustCanyon(4, 0.5), EditorButtonAction::AdjustCanyon(4, 3.0), btn_bg, btn_border);
            spawn_step_row(panel, "Water Y", NumericFieldId::CanyonWaterY, EditorButtonAction::AdjustCanyon(0, -1.0), EditorButtonAction::AdjustCanyon(0, -0.25), EditorButtonAction::AdjustCanyon(0, 0.25), EditorButtonAction::AdjustCanyon(0, 1.0), btn_bg, btn_border);

            // Delete Button
            spawn_btn(panel, "DELETE SELECTED (Del)", EditorButtonAction::DeleteSelected, danger_bg, danger_border, Some(354.0));
        });

    // 3. BOTTOM STATUS BAR
    commands
        .spawn((
            EditorUiPanel,
            Hovered::default(),
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(8.0),
                left: px(8.0),
                right: px(8.0),
                padding: UiRect::axes(px(12.0), px(6.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::all(px(1.2)),
                border_radius: BorderRadius::all(px(7.0)),
                ..default()
            },
            BackgroundColor(panel_bg),
            BorderColor::all(panel_border),
        ))
        .with_children(|bar| {
            bar.spawn((
                EditorStatusText,
                Text::new("Ready"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.85, 0.96, 0.88)),
            ));
            bar.spawn((
                Text::new("WASD:Pan | RMB:Orbit | Wheel:Zoom | Q/E:Yaw | R/T:Scale | U/J:Height | M:Mirror | F:Focus | Ctrl+Z/Y/D/S"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.62, 0.70, 0.82)),
            ));
        });
}

// -----------------------------------------------------------------------------
// Camera Controls
// -----------------------------------------------------------------------------

fn compute_camera_transform(cam: &EditorCamera) -> Transform {
    let dir = Vec3::new(
        cam.yaw.sin() * cam.pitch.cos(),
        cam.pitch.sin(),
        cam.yaw.cos() * cam.pitch.cos(),
    );
    let pos = cam.focus + dir * cam.distance;
    Transform::from_translation(pos).looking_at(cam.focus, Vec3::Y)
}

fn editor_camera_controls(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut motion_ev: MessageReader<MouseMotion>,
    mut wheel_ev: MessageReader<MouseWheel>,
    ui_hover_q: Query<&Hovered, With<EditorUiPanel>>,
    state: Res<EditorState>,
    mut cam_q: Query<(&mut EditorCamera, &mut Transform)>,
) {
    let Ok((mut cam, mut tf)) = cam_q.single_mut() else {
        return;
    };
    let ui_hovered = ui_hover_q.iter().any(|h| h.get());
    let dt = time.delta_secs();

    let mut mouse_delta = Vec2::ZERO;
    for ev in motion_ev.read() {
        mouse_delta += ev.delta;
    }
    let mut wheel_delta = 0.0f32;
    for ev in wheel_ev.read() {
        wheel_delta += ev.y;
    }

    // Orbit with Right Mouse Button
    if mouse_buttons.pressed(MouseButton::Right) && !ui_hovered {
        cam.yaw -= mouse_delta.x * 0.0055;
        cam.pitch = (cam.pitch + mouse_delta.y * 0.0055).clamp(0.18, 1.52);
    }

    // Pan with Middle Mouse Button
    if mouse_buttons.pressed(MouseButton::Middle) && !ui_hovered {
        let forward_xz = Vec3::new(-cam.yaw.sin(), 0.0, -cam.yaw.cos()).normalize_or_zero();
        let right_xz = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin()).normalize_or_zero();
        let pan_scale = cam.distance * 0.0014;
        cam.focus += (-right_xz * mouse_delta.x + forward_xz * mouse_delta.y) * pan_scale;
    }

    // Zoom with Mouse Wheel
    if wheel_delta.abs() > 1e-4 && !ui_hovered {
        let factor = if wheel_delta > 0.0 { 0.88 } else { 1.13 };
        cam.distance = (cam.distance * factor).clamp(8.0, 320.0);
    }

    // WASD / Arrow Panning (ignore when Ctrl is held so Ctrl+S/D/Z don't pan)
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if !ctrl && state.active_input.is_none() && !state.input_consumed_keys_this_frame {
        let mut move_dir = Vec2::ZERO;
        if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
            move_dir.y += 1.0;
        }
        if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
            move_dir.y -= 1.0;
        }
        if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
            move_dir.x -= 1.0;
        }
        if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
            move_dir.x += 1.0;
        }
        if move_dir.length_squared() > 0.0 {
            let forward_xz = Vec3::new(-cam.yaw.sin(), 0.0, -cam.yaw.cos()).normalize_or_zero();
            let right_xz = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin()).normalize_or_zero();
            let sprint = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
                2.8
            } else {
                1.0
            };
            let speed = (cam.distance * 0.85).clamp(24.0, 220.0) * sprint;
            cam.focus += (right_xz * move_dir.x + forward_xz * move_dir.y).normalize_or_zero()
                * speed
                * dt;
        }
    }

    *tf = compute_camera_transform(&cam);
}

// -----------------------------------------------------------------------------
// Transform Getters / Setters for Every Config Category
// -----------------------------------------------------------------------------

fn get_selection_pos(cfg: &GameConfig, key: SelectionKey) -> Option<Vec3> {
    match key.category {
        EditorCategory::Tree => cfg.map.trees.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Mountain => cfg.map.mountains.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Waterfall => cfg.map.waterfalls.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Pond => cfg.map.ponds.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Turret => cfg.map.turrets.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Barracks => cfg.map.barracks.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Fountain => cfg.map.fountains.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Ancient => cfg.map.ancients.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::Obstacle => cfg.obstacles.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::NeutralCamp => cfg.neutral_camps.camps.get(key.index).map(|x| Vec3::new(x.center.0, x.center.1, x.center.2)),
        EditorCategory::SwingPoint => cfg.map.swing_points.get(key.index).map(|x| Vec3::new(x.pulley_pos.0, x.pulley_pos.1, x.pulley_pos.2)),
        EditorCategory::Terrain => cfg.map.terrains.get(key.index).map(|x| x.model_transform.location_vec()),
        EditorCategory::LaneWaypoint => cfg.map.lanes.get(key.index).and_then(|l| l.waypoints.get(key.sub_index)).map(|w| Vec3::new(w.0, w.1, w.2)),
        EditorCategory::EntranceStair => cfg.map.lanes.get(key.index).map(|l| {
            if key.sub_index == 0 {
                l.dawn_entrance_stair.model_transform.location_vec()
            } else {
                l.dusk_entrance_stair.model_transform.location_vec()
            }
        }),
        EditorCategory::ElevationZone => cfg.map.elevation_zones.get(key.index).map(|z| {
            let (cx, cz) = elevation_zone_centroid(&z.vertices);
            Vec3::new(cx, z.elevation, cz)
        }),
        EditorCategory::ElevationVertex => cfg.map.elevation_zones.get(key.index).and_then(|z| {
            z.vertices.get(key.sub_index).map(|&(vx, vz)| Vec3::new(vx, z.elevation, vz))
        }),
        EditorCategory::CustomStair => cfg.map.custom_stairs.get(key.index).map(|s| {
            Vec3::new(s.position.0, s.position.1, s.position.2)
        }),
        EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.model_transform.location_vec()),
    }
}

fn get_selection_transform_mut(cfg: &mut GameConfig, key: SelectionKey) -> Option<&mut ModelTransformConfig> {
    match key.category {
        EditorCategory::Tree => cfg.map.trees.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Mountain => cfg.map.mountains.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Waterfall => cfg.map.waterfalls.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Pond => cfg.map.ponds.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Turret => cfg.map.turrets.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Barracks => cfg.map.barracks.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Fountain => cfg.map.fountains.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Ancient => cfg.map.ancients.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Obstacle => cfg.obstacles.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::Terrain => cfg.map.terrains.get_mut(key.index).map(|x| &mut x.model_transform),
        EditorCategory::RoshanPit => Some(&mut cfg.map.roshan_pit.model_transform),
        EditorCategory::EntranceStair => cfg.map.lanes.get_mut(key.index).map(|l| {
            if key.sub_index == 0 {
                &mut l.dawn_entrance_stair.model_transform
            } else {
                &mut l.dusk_entrance_stair.model_transform
            }
        }),
        EditorCategory::NeutralCamp
        | EditorCategory::SwingPoint
        | EditorCategory::LaneWaypoint
        | EditorCategory::ElevationZone
        | EditorCategory::ElevationVertex
        | EditorCategory::CustomStair => None,
    }
}

fn sync_tree_biome_for_index(cfg: &mut GameConfig, idx: usize) -> bool {
    let Some(tree) = cfg.map.trees.get_mut(idx) else {
        return false;
    };
    let b = &cfg.map.biome;
    tree.model_transform.scale.0 = tree.model_transform.scale.0.clamp(b.tree_min_scale.0, b.tree_max_scale.0);
    tree.model_transform.scale.1 = tree.model_transform.scale.1.clamp(b.tree_min_scale.1, b.tree_max_scale.1);
    tree.model_transform.scale.2 = tree.model_transform.scale.2.clamp(b.tree_min_scale.2, b.tree_max_scale.2);
    false
}

fn sync_entity_transform_live(
    cfg: &GameConfig,
    key: SelectionKey,
    ent_q: &mut Query<(&EditorMapEntity, &mut Transform)>,
) {
    for (me, mut tf) in ent_q.iter_mut() {
        if me.key == key {
            match key.category {
                EditorCategory::NeutralCamp => {
                    if let Some(c) = cfg.neutral_camps.camps.get(key.index) {
                        tf.translation = Vec3::new(c.center.0, c.center.1 + 1.8, c.center.2);
                    }
                }
                EditorCategory::SwingPoint => {
                    if let Some(sp) = cfg.map.swing_points.get(key.index) {
                        tf.translation = Vec3::new(sp.pulley_pos.0, sp.pulley_pos.1, sp.pulley_pos.2);
                    }
                }
                EditorCategory::LaneWaypoint => {
                    if let Some(w) = cfg.map.lanes.get(key.index).and_then(|l| l.waypoints.get(key.sub_index)) {
                        tf.translation = Vec3::new(w.0, w.1 + 0.5, w.2);
                    }
                }
                EditorCategory::Pond => {
                    if let Some(p) = cfg.map.ponds.get(key.index) {
                        let mut t = p.model_transform.to_transform();
                        t.translation.y += 0.08;
                        t.scale = Vec3::new(p.radius_x * t.scale.x.abs(), 1.0, p.radius_z * t.scale.z.abs());
                        *tf = t;
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = cfg.map.custom_stairs.get(key.index) {
                        *tf = Transform::from_xyz(s.position.0, s.position.1, s.position.2)
                            .with_rotation(Quat::from_rotation_y(s.yaw_deg.to_radians()));
                    }
                }
                EditorCategory::ElevationZone => {
                    if let Some(z) = cfg.map.elevation_zones.get(key.index) {
                        let (cx, cz) = elevation_zone_centroid(&z.vertices);
                        tf.translation = Vec3::new(cx, z.elevation + 0.65, cz);
                    }
                }
                EditorCategory::ElevationVertex => {
                    if let Some(z) = cfg.map.elevation_zones.get(key.index) {
                        if let Some(&(vx, vz)) = z.vertices.get(key.sub_index) {
                            tf.translation = Vec3::new(vx, z.elevation + 0.5, vz);
                        }
                    }
                }
                _ => {
                    let computed = match key.category {
                        EditorCategory::Tree => cfg.map.trees.get(key.index).map(game_synced_tree_tf),
                        EditorCategory::Mountain => cfg.map.mountains.get(key.index).map(|x| x.model_transform.to_transform()),
                        EditorCategory::Waterfall => cfg.map.waterfalls.get(key.index).map(|x| x.model_transform.to_transform()),
                        EditorCategory::Turret => cfg.map.turrets.get(key.index).map(game_synced_turret_tf),
                        EditorCategory::Barracks => cfg.map.barracks.get(key.index).map(game_synced_barracks_tf),
                        EditorCategory::Fountain => cfg.map.fountains.get(key.index).map(game_synced_fountain_tf),
                        EditorCategory::Ancient => cfg.map.ancients.get(key.index).map(game_synced_ancient_tf),
                        EditorCategory::Obstacle => cfg.obstacles.get(key.index).map(|x| x.model_transform.to_transform()),
                        EditorCategory::Terrain => cfg.map.terrains.get(key.index).map(|x| x.model_transform.to_transform()),
                        EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.model_transform.to_transform()),
                        EditorCategory::EntranceStair => cfg.map.lanes.get(key.index).map(|l| {
                            if key.sub_index == 0 {
                                l.dawn_entrance_stair.model_transform.to_transform()
                            } else {
                                l.dusk_entrance_stair.model_transform.to_transform()
                            }
                        }),
                        _ => None,
                    };
                    if let Some(new_tf) = computed {
                        *tf = new_tf;
                    }
                }
            }
            break;
        }
    }
}

// -----------------------------------------------------------------------------
// Viewport Picking, Dragging & Placement
// -----------------------------------------------------------------------------

fn ray_ground_intersection(ray: Ray3d, plane_y: f32) -> Option<Vec3> {
    let dir_y = ray.direction.y;
    if dir_y.abs() < 1e-5 {
        return None;
    }
    let t = (plane_y - ray.origin.y) / dir_y;
    if t <= 0.0 {
        return None;
    }
    Some(ray.origin + *ray.direction * t)
}

fn editor_viewport_picking_and_drag(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<EditorCamera>>,
    ui_hover_q: Query<&Hovered, With<EditorUiPanel>>,
    mut ent_q: Query<(&EditorMapEntity, &mut Transform)>,
    mut state: ResMut<EditorState>,
) {
    let Ok(window) = window_q.single() else { return };
    let Ok((camera, cam_gtf)) = cam_q.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) else { return };

    let ui_hovered = ui_hover_q.iter().any(|h| h.get());

    if mouse_buttons.just_released(MouseButton::Left) {
        if state.dragging_selected {
            state.dragging_selected = false;
            if let Some(sel) = state.selected {
                if sel.category == EditorCategory::Tree
                    && sync_tree_biome_for_index(&mut state.config, sel.index)
                {
                    state.needs_scene_rebuild = true;
                }
            }
        }
        return;
    }

    if ui_hovered {
        return;
    }

    // Left-click: either place new object or pick existing object
    if mouse_buttons.just_pressed(MouseButton::Left) {
        if state.tool != EditorToolMode::Select {
            if let Some(hit) = ray_ground_intersection(ray, 0.0) {
                let x = state.snap_val(hit.x);
                let z = state.snap_val(hit.z);
                let ground_y = canyon_sample_height(&state.config.map.canyon, x, z);
                spawn_new_object_at(&mut state, x, ground_y, z);
            }
            return;
        }

        // Ray-sphere picking against all EditorMapEntity
        let mut best: Option<(f32, SelectionKey, Vec3)> = None;
        for (me, tf) in ent_q.iter() {
            let center = tf.translation + Vec3::Y * (me.pick_height * 0.35);
            let to_c = center - ray.origin;
            let t = to_c.dot(*ray.direction);
            if t <= 0.0 {
                continue;
            }
            let closest = ray.origin + *ray.direction * t;
            let dist = closest.distance(center);
            if dist <= me.pick_radius {
                if best.map(|(bt, _, _)| t < bt).unwrap_or(true) {
                    best = Some((t, me.key, tf.translation));
                }
            }
        }

        if let Some((_, key, obj_pos)) = best {
            state.selected = Some(key);
            state.inspector_tab = InspectorTab::Object;
            if let Some(hit) = ray_ground_intersection(ray, obj_pos.y) {
                state.push_undo();
                state.dragging_selected = true;
                state.drag_offset_xz = Vec2::new(obj_pos.x - hit.x, obj_pos.z - hit.z);
            }
        } else {
            state.selected = None;
            state.dragging_selected = false;
        }
        return;
    }

    // Active drag
    if state.dragging_selected && mouse_buttons.pressed(MouseButton::Left) {
        let Some(sel) = state.selected else { return };
        let cur_y = get_selection_pos(&state.config, sel).map(|p| p.y).unwrap_or(0.0);
        if let Some(hit) = ray_ground_intersection(ray, cur_y) {
            let nx = state.snap_val(hit.x + state.drag_offset_xz.x);
            let nz = state.snap_val(hit.z + state.drag_offset_xz.y);
            match sel.category {
                EditorCategory::NeutralCamp => {
                    if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                        c.center.0 = nx;
                        c.center.2 = nz;
                    }
                }
                EditorCategory::SwingPoint => {
                    if let Some(sp) = state.config.map.swing_points.get_mut(sel.index) {
                        let dx = nx - sp.pulley_pos.0;
                        let dz = nz - sp.pulley_pos.2;
                        sp.pulley_pos.0 = nx;
                        sp.pulley_pos.2 = nz;
                        sp.point_a.0 += dx;
                        sp.point_a.2 += dz;
                        sp.point_b.0 += dx;
                        sp.point_b.2 += dz;
                    }
                }
                EditorCategory::LaneWaypoint => {
                    if let Some(w) = state
                        .config
                        .map
                        .lanes
                        .get_mut(sel.index)
                        .and_then(|l| l.waypoints.get_mut(sel.sub_index))
                    {
                        w.0 = nx;
                        w.2 = nz;
                    }
                    state.needs_lanes_rebuild = true;
                }
                EditorCategory::ElevationZone => {
                    let mut is_depressed = false;
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let (cx, cz) = elevation_zone_centroid(&z.vertices);
                        let dx = nx - cx;
                        let dz = nz - cz;
                        if dx.abs() > 1e-4 || dz.abs() > 1e-4 {
                            for v in &mut z.vertices {
                                v.0 = ((v.0 + dx) * 100.0).round() / 100.0;
                                v.1 = ((v.1 + dz) * 100.0).round() / 100.0;
                            }
                            is_depressed = z.elevation < -0.05;
                            state.needs_scene_rebuild = true;
                        }
                    }
                    if is_depressed {
                        state.needs_canyon_rebuild = true;
                    }
                }
                EditorCategory::ElevationVertex => {
                    let mut is_depressed = false;
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        if let Some(v) = z.vertices.get_mut(sel.sub_index) {
                            if (v.0 - nx).abs() > 1e-4 || (v.1 - nz).abs() > 1e-4 {
                                v.0 = nx;
                                v.1 = nz;
                                is_depressed = z.elevation < -0.05;
                                state.needs_scene_rebuild = true;
                            }
                        }
                    }
                    if is_depressed {
                        state.needs_canyon_rebuild = true;
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        s.position.0 = nx;
                        s.position.2 = nz;
                    }
                }
                _ => {
                    if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                        tf.location.0 = nx;
                        tf.location.2 = nz;
                    }
                }
            }
            state.dirty = true;
            sync_entity_transform_live(&state.config, sel, &mut ent_q);
        }
    }
}

fn spawn_new_object_at(state: &mut EditorState, x: f32, y: f32, z: f32) {
    state.push_undo();
    match state.tool {
        EditorToolMode::PlaceTree => {
            let id = state.next_unique_id("tree_custom");
            let is_left = is_left_of_river(&state.config.map.canyon, x, z);
            let model_path = if is_left {
                state.config.map.biome.left_tree_model_path.clone()
            } else {
                state.config.map.biome.right_tree_model_path.clone()
            };
            let s = state.config.map.biome.tree_min_scale;
            let avg_s = (
                (s.0 + state.config.map.biome.tree_max_scale.0) * 0.5,
                (s.1 + state.config.map.biome.tree_max_scale.1) * 0.5,
                (s.2 + state.config.map.biome.tree_max_scale.2) * 0.5,
            );
            state.config.map.trees.push(TreeDef {
                id: id.clone(),
                model_path,
                collider_offset: (0.0, 0.0, 0.0),
                model_transform: ModelTransformConfig {
                    location: (x, y, z),
                    rotation: (0.0, 0.0, 0.0),
                    scale: avg_s,
                },
                tree_size: TreeSize::Large,
                trunk_radius: 0.72,
                trunk_height: 4.2,
                canopy_radius: 3.1,
                canopy_height: 3.8,
                trunk_color_rgb: (0.34, 0.23, 0.14),
                canopy_color_rgb: (0.16, 0.44, 0.22),
                occlusion_fade_enabled: true,
            });
            let idx = state.config.map.trees.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Tree, index: idx, sub_index: 0 });
            state.set_status(format!("Placed biome-matched tree '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceMountain => {
            let id = state.next_unique_id("mtn_custom");
            state.config.map.mountains.push(MountainDef {
                id: id.clone(),
                model_path: "models/mtn_jungle_nw_waterfall_crag2.glb".to_string(),
                collider_offset: (0.0, 0.0, 0.0),
                model_transform: ModelTransformConfig {
                    location: (x, y, z),
                    rotation: (0.0, 0.0, 0.0),
                    scale: (14.0, 16.0, 14.0),
                },
                size: (1.0, 1.5, 1.0),
                color_rgb: (0.39, 0.38, 0.36),
                roughness: 0.88,
                climbable: false,
                occlusion_fade_enabled: true,
            });
            let idx = state.config.map.mountains.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Mountain, index: idx, sub_index: 0 });
            state.set_status(format!("Placed mountain '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceObstacle => {
            let id = state.next_unique_id("obs_custom");
            state.config.obstacles.push(ObstacleDef {
                id: id.clone(),
                model_path: "models/sandbag.glb".to_string(),
                collider_offset: (0.0, 0.0, 0.0),
                model_transform: ModelTransformConfig {
                    location: (x, y + 0.5, z),
                    rotation: (0.0, 0.0, 0.0),
                    scale: (5.0, 5.0, 5.0),
                },
                kind: CoverKind::Sandbag,
                size: (1.5, 0.4, 0.5),
                can_vault: true,
                vault_sides: vec![moba_shared::VaultSide::PosZ, moba_shared::VaultSide::NegZ],
                vault_height_offset: 0.0,
                color_rgb: (0.47, 0.46, 0.43),
                roughness: 0.82,
                occlusion_fade_enabled: false,
            });
            let idx = state.config.obstacles.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Obstacle, index: idx, sub_index: 0 });
            state.set_status(format!("Placed obstacle '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceWaterfall => {
            let id = state.next_unique_id("waterfall_custom");
            state.config.map.waterfalls.push(WaterfallDef {
                id: id.clone(),
                model_path: "models/waterfall_rock_tier.glb".to_string(),
                model_transform: ModelTransformConfig {
                    location: (x, y + 4.0, z),
                    rotation: (0.0, 0.0, 0.0),
                    scale: (1.0, 1.0, 1.0),
                },
                size: (10.0, 14.0, 1.8),
                water_color_rgb: (0.42, 0.86, 0.98),
                foam_emissive_rgb: (0.85, 1.85, 2.40),
                mist_particle_interval_secs: 0.08,
                occlusion_fade_enabled: false,
            });
            let idx = state.config.map.waterfalls.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Waterfall, index: idx, sub_index: 0 });
            state.set_status(format!("Placed waterfall '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlacePond => {
            let id = state.next_unique_id("pond_custom");
            state.config.map.ponds.push(PondDef {
                id: id.clone(),
                model_transform: ModelTransformConfig {
                    location: (x, y, z),
                    rotation: (0.0, 0.0, 0.0),
                    scale: (1.0, 1.0, 1.0),
                },
                radius_x: 12.0,
                radius_z: 10.0,
                depth: 1.5,
                deep_color_rgb: (0.03, 0.28, 0.20),
                shallow_color_rgb: (0.08, 0.48, 0.30),
                rim_color_rgb: (0.16, 0.24, 0.14),
                lily_density: 0.75,
                koi_count: 2,
                ripple_speed: 1.0,
                occlusion_fade_enabled: false,
            });
            let idx = state.config.map.ponds.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Pond, index: idx, sub_index: 0 });
            state.set_status(format!("Placed realistic emerald pond '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceCamp => {
            let id = state.next_unique_id("camp_custom");
            let side = if x < -20.0 {
                TeamId::Dawn
            } else if x > 20.0 {
                TeamId::Dusk
            } else {
                TeamId::Neutral
            };
            state.config.neutral_camps.camps.push(NeutralCampDef {
                id: id.clone(),
                team_side: side,
                center: (x, y, z),
                spawn_box_radius: 6.5,
                creep_type_ids: vec!["satyr_scout".to_string(), "satyr_scout".to_string()],
            });
            let idx = state.config.neutral_camps.camps.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::NeutralCamp, index: idx, sub_index: 0 });
            state.set_status(format!("Placed neutral camp '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceTurret => {
            let id = state.next_unique_id("turret_custom");
            let team = if x < 0.0 { TeamId::Dawn } else { TeamId::Dusk };
            let lane = if z < -30.0 {
                LaneId::Top
            } else if z > 30.0 {
                LaneId::Bot
            } else {
                LaneId::Mid
            };
            let template = state.config.map.turrets.first().cloned();
            let mut t = template.unwrap_or_else(|| TurretDef {
                id: id.clone(),
                model_path: "models/turret.glb".to_string(),
                collider_offset: (0.0, 0.0, 0.0),
                model_transform: ModelTransformConfig {
                    location: (x, y - 1.0, z),
                    rotation: (0.0, if team == TeamId::Dawn { 0.0 } else { 180.0 }, 0.0),
                    scale: (5.0, 5.0, 5.0),
                },
                team,
                lane,
                tier: 2,
                base_radius: 0.5,
                height: 0.5,
                head_radius: 1.25,
                max_hp: 2400.0,
                armor: 14.0,
                bullet_damage: 18.0,
                fire_rate_secs: 0.12,
                projectile_speed: 95.0,
                bullet_max_range: 24.0,
                vision_range: 20.0,
                attack_range: 22.0,
                gold_bounty: 280,
                xp_bounty: 240,
                backdoor_protection_requires_creeps: true,
                color_rgb: (0.44, 0.48, 0.46),
                crystal_emissive_rgb: (0.35, 4.8, 3.4),
                occlusion_fade_enabled: false,
            });
            t.id = id.clone();
            t.team = team;
            t.lane = lane;
            t.model_transform.location = (x, y - 1.0, z);
            t.model_transform.rotation = (0.0, if team == TeamId::Dawn { 0.0 } else { 180.0 }, 0.0);
            state.config.map.turrets.push(t);
            let idx = state.config.map.turrets.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::Turret, index: idx, sub_index: 0 });
            state.set_status(format!("Placed turret '{}' at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceElevationHigh => {
            let id = state.next_unique_id("high_ground");
            let verts = build_regular_polygon_xz(x, z, 10.0, 4);
            state.config.map.elevation_zones.push(ElevationZoneDef {
                id: id.clone(),
                elevation: 3.0,
                vertices: verts,
                top_color_rgb: (0.28, 0.42, 0.26),
                wall_color_rgb: (0.36, 0.34, 0.31),
                roughness: 0.90,
            });
            let idx = state.config.map.elevation_zones.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::ElevationZone, index: idx, sub_index: 0 });
            state.set_status(format!("Placed High Ground '{}' (+3.0m) at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceElevationLow => {
            let id = state.next_unique_id("low_ground");
            let verts = build_regular_polygon_xz(x, z, 10.0, 4);
            state.config.map.elevation_zones.push(ElevationZoneDef {
                id: id.clone(),
                elevation: -3.0,
                vertices: verts,
                top_color_rgb: (0.22, 0.25, 0.28),
                wall_color_rgb: (0.30, 0.28, 0.26),
                roughness: 0.92,
            });
            let idx = state.config.map.elevation_zones.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::ElevationZone, index: idx, sub_index: 0 });
            state.needs_canyon_rebuild = true;
            state.set_status(format!("Placed Low Ground '{}' (-3.0m) at ({:.1}, {:.1})", id, x, z), false);
        }
        EditorToolMode::PlaceStair => {
            let id = state.next_unique_id("stair");
            let ground_y = moba_shared::sample_elevation_zones_height(&state.config.map.elevation_zones, x, z)
                .unwrap_or(0.0);
            state.config.map.custom_stairs.push(CustomStairDef {
                id: id.clone(),
                position: (x, ground_y, z),
                yaw_deg: 0.0,
                width: 5.0,
                length: 6.0,
                height: 3.0,
                step_count: 10,
                model_path: String::new(),
                model_scale: (1.0, 1.0, 1.0),
                model_offset: (0.0, 0.0, 0.0),
                model_yaw_offset_deg: 0.0,
                color_rgb: (0.56, 0.54, 0.50),
                roughness: 0.85,
            });
            let idx = state.config.map.custom_stairs.len() - 1;
            state.selected = Some(SelectionKey { category: EditorCategory::CustomStair, index: idx, sub_index: 0 });
            state.set_status(format!("Placed Stair '{}' at ({:.1}, {:.1}, {:.1})", id, x, ground_y, z), false);
        }
        EditorToolMode::Select => return,
    }
    state.needs_scene_rebuild = true;
}

// -----------------------------------------------------------------------------
// Actions, Keyboard Shortcuts & UI Buttons
// -----------------------------------------------------------------------------

fn execute_editor_action(
    action: EditorButtonAction,
    state: &mut EditorState,
    cam_q: &mut Query<&mut EditorCamera>,
    ent_q: &mut Query<(&EditorMapEntity, &mut Transform)>,
) {
    match action {
        EditorButtonAction::SetTool(mode) => {
            state.tool = mode;
            state.set_status(format!("Tool: {}", mode.label()), false);
        }
        EditorButtonAction::SetTab(tab) => {
            state.inspector_tab = tab;
        }
        EditorButtonAction::CycleGridSnap => {
            state.grid_snap = match state.grid_snap as i32 {
                0 => 1.0,
                1 => 2.0,
                2 => 5.0,
                _ => 0.0,
            };
            state.set_status(
                if state.grid_snap > 0.0 {
                    format!("Grid Snap: {:.0} units", state.grid_snap)
                } else {
                    "Grid Snap: OFF".to_string()
                },
                false,
            );
        }
        EditorButtonAction::ToggleGrid => state.show_grid = !state.show_grid,
        EditorButtonAction::ToggleLanes => state.show_lanes = !state.show_lanes,
        EditorButtonAction::ToggleRanges => state.show_ranges = !state.show_ranges,
        EditorButtonAction::ToggleColliders => {
            state.show_colliders = !state.show_colliders;
            state.set_status(format!("Physics Colliders Overlay: {}", if state.show_colliders { "ON" } else { "OFF" }), false);
        }
        EditorButtonAction::ToggleCanyonOverlay => state.show_canyon_overlay = !state.show_canyon_overlay,
        EditorButtonAction::CameraPreset(p) => {
            if let Ok(mut cam) = cam_q.single_mut() {
                match p {
                    1 => { cam.focus = Vec3::ZERO; cam.yaw = 0.0; cam.pitch = 0.92; cam.distance = 130.0; }
                    2 => { cam.focus = Vec3::ZERO; cam.yaw = 0.0; cam.pitch = 1.50; cam.distance = 280.0; }
                    3 => { cam.focus = Vec3::new(-state.config.map.map_dimensions.0 * 0.42, 2.0, 0.0); cam.yaw = 0.0; cam.pitch = 0.90; cam.distance = 95.0; }
                    _ => { cam.focus = Vec3::new(state.config.map.map_dimensions.0 * 0.42, 2.0, 0.0); cam.yaw = 0.0; cam.pitch = 0.90; cam.distance = 95.0; }
                }
            }
        }
        EditorButtonAction::Undo => state.undo(),
        EditorButtonAction::Redo => state.redo(),
        EditorButtonAction::SaveConfig => {
            match save_map_sections_to_config_ron(&state.config, &state.config_path) {
                Ok(backup_path) => {
                    state.dirty = false;
                    state.set_status(
                        format!(
                            "SAVED '{}' successfully! (Backup: '{}')",
                            state.config_path.display(),
                            backup_path.display()
                        ),
                        false,
                    );
                }
                Err(e) => {
                    state.set_status(format!("SAVE FAILED: {}", e), true);
                }
            }
        }
        EditorButtonAction::AlignCanyonMountains => {
            state.push_undo();
            align_canyon_mountains_to_rim(
                &state.config.map.canyon,
                &state.config.physics.canyon_mountain_align,
                &mut state.config.map.mountains,
            );
            state.needs_scene_rebuild = true;
            state.set_status("Aligned all canyon rim mountains automatically.", false);
        }
        EditorButtonAction::AdjustPos(axis, delta) => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            match sel.category {
                EditorCategory::NeutralCamp => {
                    if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                        match axis { 0 => c.center.0 += delta, 1 => c.center.1 += delta, _ => c.center.2 += delta }
                    }
                }
                EditorCategory::SwingPoint => {
                    if let Some(sp) = state.config.map.swing_points.get_mut(sel.index) {
                        match axis {
                            0 => { sp.pulley_pos.0 += delta; sp.point_a.0 += delta; sp.point_b.0 += delta; }
                            1 => { sp.pulley_pos.1 += delta; }
                            _ => { sp.pulley_pos.2 += delta; sp.point_a.2 += delta; sp.point_b.2 += delta; }
                        }
                    }
                }
                EditorCategory::LaneWaypoint => {
                    if let Some(w) = state.config.map.lanes.get_mut(sel.index).and_then(|l| l.waypoints.get_mut(sel.sub_index)) {
                        match axis { 0 => w.0 += delta, 1 => w.1 += delta, _ => w.2 += delta }
                    }
                    state.needs_lanes_rebuild = true;
                }
                EditorCategory::ElevationZone => {
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let was_depressed = z.elevation < -0.05;
                        match axis {
                            0 => { for v in &mut z.vertices { v.0 += delta; } }
                            1 => { z.elevation = ((z.elevation + delta).clamp(-20.0, 20.0) * 100.0).round() / 100.0; }
                            _ => { for v in &mut z.vertices { v.1 += delta; } }
                        }
                        state.needs_scene_rebuild = true;
                        if was_depressed || z.elevation < -0.05 {
                            state.needs_canyon_rebuild = true;
                        }
                    }
                }
                EditorCategory::ElevationVertex => {
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let was_depressed = z.elevation < -0.05;
                        match axis {
                            0 => { if let Some(v) = z.vertices.get_mut(sel.sub_index) { v.0 += delta; } }
                            1 => { z.elevation = ((z.elevation + delta).clamp(-20.0, 20.0) * 100.0).round() / 100.0; }
                            _ => { if let Some(v) = z.vertices.get_mut(sel.sub_index) { v.1 += delta; } }
                        }
                        state.needs_scene_rebuild = true;
                        if was_depressed || z.elevation < -0.05 {
                            state.needs_canyon_rebuild = true;
                        }
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        match axis { 0 => s.position.0 += delta, 1 => s.position.1 += delta, _ => s.position.2 += delta }
                    }
                }
                _ => {
                    if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                        match axis { 0 => tf.location.0 += delta, 1 => tf.location.1 += delta, _ => tf.location.2 += delta }
                    }
                }
            }
            if sel.category == EditorCategory::Tree && sync_tree_biome_for_index(&mut state.config, sel.index) {
                state.needs_scene_rebuild = true;
            } else {
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        EditorButtonAction::AdjustRot(axis, delta) => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            match sel.category {
                EditorCategory::CustomStair => {
                    if axis == 1 {
                        if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                            s.yaw_deg = (s.yaw_deg + delta).rem_euclid(360.0);
                        }
                    }
                }
                EditorCategory::ElevationZone | EditorCategory::ElevationVertex => {
                    if axis == 1 {
                        if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                            let (cx, cz) = elevation_zone_centroid(&z.vertices);
                            let rad = delta.to_radians();
                            let (sin_a, cos_a) = rad.sin_cos();
                            for v in &mut z.vertices {
                                let rx = v.0 - cx;
                                let rz = v.1 - cz;
                                v.0 = ((cx + rx * cos_a - rz * sin_a) * 100.0).round() / 100.0;
                                v.1 = ((cz + rx * sin_a + rz * cos_a) * 100.0).round() / 100.0;
                            }
                            state.needs_scene_rebuild = true;
                            if z.elevation < -0.05 {
                                state.needs_canyon_rebuild = true;
                            }
                        }
                    }
                }
                _ => {
                    if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                        match axis {
                            0 => tf.rotation.0 = (tf.rotation.0 + delta).rem_euclid(360.0),
                            1 => tf.rotation.1 = (tf.rotation.1 + delta).rem_euclid(360.0),
                            _ => tf.rotation.2 = (tf.rotation.2 + delta).rem_euclid(360.0),
                        }
                    }
                }
            }
            sync_entity_transform_live(&state.config, sel, ent_q);
        }
        EditorButtonAction::AdjustScale(axis, delta) => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            if sel.category == EditorCategory::NeutralCamp {
                if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                    c.spawn_box_radius = (c.spawn_box_radius + delta).clamp(2.0, 20.0);
                }
                return;
            }
            if matches!(sel.category, EditorCategory::ElevationZone | EditorCategory::ElevationVertex) {
                if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                    let (cx, cz) = elevation_zone_centroid(&z.vertices);
                    let factor = (1.0 + delta * 0.15).clamp(0.5, 2.0);
                    for v in &mut z.vertices {
                        v.0 = ((cx + (v.0 - cx) * factor) * 100.0).round() / 100.0;
                        v.1 = ((cz + (v.1 - cz) * factor) * 100.0).round() / 100.0;
                    }
                    state.needs_scene_rebuild = true;
                    if z.elevation < -0.05 {
                        state.needs_canyon_rebuild = true;
                    }
                }
                return;
            }
            if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    if !s.model_path.trim().is_empty() {
                        match axis {
                            0 => s.model_scale.0 = (s.model_scale.0 + delta).max(0.05),
                            1 => s.model_scale.1 = (s.model_scale.1 + delta).max(0.05),
                            2 => s.model_scale.2 = (s.model_scale.2 + delta).max(0.05),
                            _ => {
                                s.model_scale.0 = (s.model_scale.0 + delta).max(0.05);
                                s.model_scale.1 = (s.model_scale.1 + delta).max(0.05);
                                s.model_scale.2 = (s.model_scale.2 + delta).max(0.05);
                            }
                        }
                    } else if axis == 1 {
                        s.height = (s.height + delta).clamp(0.5, 20.0);
                    } else {
                        s.width = (s.width + delta).clamp(1.0, 30.0);
                        s.length = (s.length + delta).clamp(1.0, 40.0);
                    }
                    state.needs_scene_rebuild = true;
                }
                return;
            }
            if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                match axis {
                    0 => tf.scale.0 = (tf.scale.0 + delta).max(0.1),
                    1 => tf.scale.1 = (tf.scale.1 + delta).max(0.1),
                    2 => tf.scale.2 = (tf.scale.2 + delta).max(0.1),
                    _ => {
                        tf.scale.0 = (tf.scale.0 + delta).max(0.1);
                        tf.scale.1 = (tf.scale.1 + delta).max(0.1);
                        tf.scale.2 = (tf.scale.2 + delta).max(0.1);
                    }
                }
            }
            if sel.category == EditorCategory::Tree {
                sync_tree_biome_for_index(&mut state.config, sel.index);
            }
            sync_entity_transform_live(&state.config, sel, ent_q);
        }
        EditorButtonAction::AdjustColSize(axis, delta) => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            match sel.category {
                EditorCategory::Mountain => {
                    if let Some(m) = state.config.map.mountains.get_mut(sel.index) {
                        match axis {
                            0 => m.size.0 = (m.size.0 + delta).max(0.05),
                            1 => m.size.1 = (m.size.1 + delta).max(0.05),
                            _ => m.size.2 = (m.size.2 + delta).max(0.05),
                        }
                    }
                }
                EditorCategory::Obstacle => {
                    if let Some(o) = state.config.obstacles.get_mut(sel.index) {
                        match axis {
                            0 => o.size.0 = (o.size.0 + delta).max(0.05),
                            1 => o.size.1 = (o.size.1 + delta).max(0.05),
                            _ => o.size.2 = (o.size.2 + delta).max(0.05),
                        }
                    }
                }
                EditorCategory::Tree => {
                    if let Some(t) = state.config.map.trees.get_mut(sel.index) {
                        match axis {
                            1 => t.trunk_height = (t.trunk_height + delta).max(0.2),
                            _ => t.trunk_radius = (t.trunk_radius + delta).max(0.05),
                        }
                    }
                }
                EditorCategory::Barracks => {
                    if let Some(b) = state.config.map.barracks.get_mut(sel.index) {
                        match axis {
                            0 => b.size.0 = (b.size.0 + delta).max(0.1),
                            1 => b.size.1 = (b.size.1 + delta).max(0.1),
                            _ => b.size.2 = (b.size.2 + delta).max(0.1),
                        }
                    }
                }
                EditorCategory::Ancient => {
                    if let Some(a) = state.config.map.ancients.get_mut(sel.index) {
                        match axis {
                            0 => a.base_size.0 = (a.base_size.0 + delta).max(0.1),
                            1 => a.base_size.1 = (a.base_size.1 + delta).max(0.1),
                            _ => a.base_size.2 = (a.base_size.2 + delta).max(0.1),
                        }
                    }
                }
                EditorCategory::Turret => {
                    if let Some(t) = state.config.map.turrets.get_mut(sel.index) {
                        match axis {
                            1 => t.height = (t.height + delta).max(0.1),
                            _ => t.base_radius = (t.base_radius + delta).max(0.1),
                        }
                    }
                }
                EditorCategory::Pond => {
                    if let Some(p) = state.config.map.ponds.get_mut(sel.index) {
                        let step = delta * 2.0;
                        match axis {
                            0 => p.radius_x = (p.radius_x + step).clamp(2.0, 80.0),
                            1 => p.depth = (p.depth + delta).clamp(0.4, 8.0),
                            _ => p.radius_z = (p.radius_z + step).clamp(2.0, 80.0),
                        }
                    }
                    sync_entity_transform_live(&state.config, sel, ent_q);
                }
                EditorCategory::Waterfall => {
                    if let Some(w) = state.config.map.waterfalls.get_mut(sel.index) {
                        match axis {
                            0 => w.size.0 = (w.size.0 + delta * 2.0).max(1.0),
                            1 => w.size.1 = (w.size.1 + delta * 2.0).max(1.0),
                            _ => w.size.2 = (w.size.2 + delta).max(0.2),
                        }
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        match axis {
                            0 => s.width = (s.width + delta * 2.0).clamp(1.0, 30.0),
                            1 => s.height = (s.height + delta * 2.0).clamp(0.5, 20.0),
                            _ => s.length = (s.length + delta * 2.0).clamp(1.0, 40.0),
                        }
                        state.needs_scene_rebuild = true;
                    }
                }
                EditorCategory::RoshanPit => {
                    let rp = &mut state.config.map.roshan_pit;
                    match axis {
                        0 => rp.outer_radius = (rp.outer_radius + delta).max(rp.inner_radius + 0.5).max(1.0),
                        1 => rp.wall_height = (rp.wall_height + delta).max(0.2),
                        _ => rp.inner_radius = (rp.inner_radius + delta).clamp(0.5, (rp.outer_radius - 0.5).max(0.5)),
                    }
                    let (orad, wh, irad, no_glb) = (
                        rp.outer_radius,
                        rp.wall_height,
                        rp.inner_radius,
                        !custom_glb_exists(&rp.model_path),
                    );
                    if no_glb {
                        state.needs_scene_rebuild = true;
                    }
                    state.set_status(
                        format!("RoshanPit Col: OutR={:.2}, WallH={:.2}, InR={:.2}", orad, wh, irad),
                        false,
                    );
                }
                _ => {}
            }
        }
        EditorButtonAction::AdjustColOffset(axis, delta) => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            // RoshanPit uses standard collider_offset below (identical to Mountain/Obstacle/Turret)
            if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    if !s.model_path.trim().is_empty() {
                        match axis {
                            0 => s.model_offset.0 = ((s.model_offset.0 + delta) * 100.0).round() / 100.0,
                            1 => s.model_offset.1 = ((s.model_offset.1 + delta) * 100.0).round() / 100.0,
                            _ => s.model_offset.2 = ((s.model_offset.2 + delta) * 100.0).round() / 100.0,
                        }
                        let off = s.model_offset;
                        state.needs_scene_rebuild = true;
                        state.set_status(format!("Stair Model Offset: ({:.2}, {:.2}, {:.2})", off.0, off.1, off.2), false);
                    } else if axis == 0 {
                        let step_delta = if delta > 0.0 { 1i32 } else { -1i32 };
                        s.step_count = (s.step_count as i32 + step_delta).clamp(2, 40) as u32;
                        let cnt = s.step_count;
                        state.needs_scene_rebuild = true;
                        state.set_status(format!("Stair Steps: {}", cnt), false);
                    }
                }
                return;
            }
            let off_opt: Option<&mut (f32, f32, f32)> = match sel.category {
                EditorCategory::Mountain => state.config.map.mountains.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Obstacle => state.config.obstacles.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Tree => state.config.map.trees.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Turret => state.config.map.turrets.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Barracks => state.config.map.barracks.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Ancient => state.config.map.ancients.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::RoshanPit => Some(&mut state.config.map.roshan_pit.collider_offset),
                _ => None,
            };
            let msg = off_opt.map(|off| {
                match axis {
                    0 => off.0 = ((off.0 + delta) * 100.0).round() / 100.0,
                    1 => off.1 = ((off.1 + delta) * 100.0).round() / 100.0,
                    _ => off.2 = ((off.2 + delta) * 100.0).round() / 100.0,
                }
                format!("Collider Offset: ({:.2}, {:.2}, {:.2})", off.0, off.1, off.2)
            });
            if let Some(m) = msg {
                state.set_status(m, false);
            }
        }
        EditorButtonAction::SnapToGround => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            if let Some(p) = get_selection_pos(&state.config, sel) {
                let gy = canyon_sample_height(&state.config.map.canyon, p.x, p.z);
                if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                    tf.location.1 = gy;
                } else if sel.category == EditorCategory::NeutralCamp {
                    if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                        c.center.1 = gy;
                    }
                } else if sel.category == EditorCategory::CustomStair {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        s.position.1 = gy;
                    }
                } else if matches!(sel.category, EditorCategory::ElevationZone | EditorCategory::ElevationVertex) {
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let was_depressed = z.elevation < -0.05;
                        z.elevation = 0.0;
                        state.needs_scene_rebuild = true;
                        if was_depressed {
                            state.needs_canyon_rebuild = true;
                        }
                    }
                }
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        EditorButtonAction::CycleModel(dir) => {
            let Some(sel) = state.selected else { return };
            if state.available_models.is_empty() { return; }
            state.push_undo();
            let models = state.available_models.clone();
            let pick_next = |cur: &str| -> String {
                let idx = models.iter().position(|m| m == cur).unwrap_or(0);
                let len = models.len() as i32;
                let next = (idx as i32 + dir).rem_euclid(len) as usize;
                models[next].clone()
            };
            let pick_next_with_procedural = |cur: &str| -> String {
                let mut list = Vec::with_capacity(models.len() + 1);
                list.push(String::new());
                list.extend(models.iter().cloned());
                let idx = list.iter().position(|m| m == cur).unwrap_or(0);
                let len = list.len() as i32;
                let next = (idx as i32 + dir).rem_euclid(len) as usize;
                list[next].clone()
            };
            let mut changed = false;
            let mut status_msg: Option<String> = None;
            match sel.category {
                EditorCategory::Mountain => {
                    if let Some(m) = state.config.map.mountains.get_mut(sel.index) {
                        m.model_path = pick_next(&m.model_path);
                        status_msg = Some(format!("Mountain Model: {}", m.model_path));
                        changed = true;
                    }
                }
                EditorCategory::Obstacle => {
                    if let Some(o) = state.config.obstacles.get_mut(sel.index) {
                        o.model_path = pick_next(&o.model_path);
                        status_msg = Some(format!("Obstacle Model: {}", o.model_path));
                        changed = true;
                    }
                }
                EditorCategory::Waterfall => {
                    if let Some(w) = state.config.map.waterfalls.get_mut(sel.index) {
                        w.model_path = pick_next(&w.model_path);
                        status_msg = Some(format!("Waterfall Model: {}", w.model_path));
                        changed = true;
                    }
                }
                EditorCategory::Tree => {
                    if let Some(t) = state.config.map.trees.get_mut(sel.index) {
                        t.model_path = pick_next(&t.model_path);
                        status_msg = Some(format!("Tree Model: {}", t.model_path));
                        changed = true;
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        s.model_path = pick_next_with_procedural(&s.model_path);
                        if s.model_path.is_empty() {
                            status_msg = Some("Stair Model: Procedural (Bevy)".to_string());
                        } else {
                            status_msg = Some(format!("Stair Model: {}", s.model_path));
                        }
                        changed = true;
                    }
                }
                EditorCategory::EntranceStair => {
                    if let Some(l) = state.config.map.lanes.get_mut(sel.index) {
                        let st = if sel.sub_index == 0 {
                            &mut l.dawn_entrance_stair
                        } else {
                            &mut l.dusk_entrance_stair
                        };
                        st.model_path = pick_next(&st.model_path);
                        status_msg = Some(format!("Entrance Stair Model: {}", st.model_path));
                        changed = true;
                    }
                }
                EditorCategory::RoshanPit => {
                    let rp = &mut state.config.map.roshan_pit;
                    rp.model_path = pick_next_with_procedural(&rp.model_path);
                    if rp.model_path.is_empty() {
                        status_msg = Some("RoshanPit Model: Procedural Cylinder".to_string());
                    } else {
                        status_msg = Some(format!("RoshanPit Model: {}", rp.model_path));
                    }
                    changed = true;
                }
                _ => {}
            }
            if let Some(msg) = status_msg {
                state.set_status(msg, false);
            }
            if changed {
                state.needs_scene_rebuild = true;
            }
        }
        EditorButtonAction::ToggleBoolProp => {
            let Some(sel) = state.selected else { return };
            state.push_undo();
            let msg = match sel.category {
                EditorCategory::Mountain => state.config.map.mountains.get_mut(sel.index).map(|m| {
                    m.climbable = !m.climbable;
                    format!("Mountain climbable = {}", m.climbable)
                }),
                EditorCategory::Obstacle => state.config.obstacles.get_mut(sel.index).map(|o| {
                    o.can_vault = !o.can_vault;
                    format!("Obstacle can_vault = {}", o.can_vault)
                }),
                EditorCategory::Pond => state.config.map.ponds.get_mut(sel.index).map(|p| {
                    p.koi_count = (p.koi_count + 1) % 5;
                    format!("Pond koi_count = {}", p.koi_count)
                }),
                EditorCategory::Tree => state.config.map.trees.get_mut(sel.index).map(|t| {
                    t.tree_size = match t.tree_size {
                        TreeSize::Small => TreeSize::Large,
                        TreeSize::Large => TreeSize::Small,
                    };
                    format!("Tree size = {:?}", t.tree_size)
                }),
                EditorCategory::CustomStair => state.config.map.custom_stairs.get_mut(sel.index).map(|s| {
                    s.model_yaw_offset_deg = (s.model_yaw_offset_deg + 90.0).rem_euclid(360.0);
                    format!("Stair Model Yaw Offset = {:.0} deg", s.model_yaw_offset_deg)
                }),
                EditorCategory::RoshanPit => {
                    let rp = &mut state.config.map.roshan_pit;
                    rp.occlusion_fade_enabled = !rp.occlusion_fade_enabled;
                    Some(format!("RoshanPit occlusion_fade_enabled = {}", rp.occlusion_fade_enabled))
                }
                _ => None,
            };
            if let Some(m) = msg {
                if matches!(sel.category, EditorCategory::Pond | EditorCategory::CustomStair) {
                    state.needs_scene_rebuild = true;
                }
                state.set_status(m, false);
            }
        }
        EditorButtonAction::DuplicateSelected => duplicate_or_mirror_selected(state, false),
        EditorButtonAction::MirrorSelectedX => duplicate_or_mirror_selected(state, true),
        EditorButtonAction::DeleteSelected => delete_selected(state),
        EditorButtonAction::AddPolygonVertex => {
            let Some(sel) = state.selected else { return };
            if !matches!(sel.category, EditorCategory::ElevationZone | EditorCategory::ElevationVertex) {
                state.set_status("Select an ElevationZone or ElevationVertex first.", true);
                return;
            }
            state.push_undo();
            if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                let n = z.vertices.len();
                if n >= 3 {
                    let insert_after = if sel.category == EditorCategory::ElevationVertex && sel.sub_index < n {
                        sel.sub_index
                    } else {
                        let mut best_i = 0usize;
                        let mut best_d2 = -1.0_f32;
                        for i in 0..n {
                            let a = z.vertices[i];
                            let b = z.vertices[(i + 1) % n];
                            let d2 = (b.0 - a.0).powi(2) + (b.1 - a.1).powi(2);
                            if d2 > best_d2 {
                                best_d2 = d2;
                                best_i = i;
                            }
                        }
                        best_i
                    };
                    let a = z.vertices[insert_after];
                    let b = z.vertices[(insert_after + 1) % n];
                    let mid = (
                        (((a.0 + b.0) * 0.5) * 100.0).round() / 100.0,
                        (((a.1 + b.1) * 0.5) * 100.0).round() / 100.0,
                    );
                    let new_idx = insert_after + 1;
                    z.vertices.insert(new_idx, mid);
                    let total = z.vertices.len();
                    let is_depressed = z.elevation < -0.05;
                    state.selected = Some(SelectionKey {
                        category: EditorCategory::ElevationVertex,
                        index: sel.index,
                        sub_index: new_idx,
                    });
                    state.needs_scene_rebuild = true;
                    if is_depressed {
                        state.needs_canyon_rebuild = true;
                    }
                    state.set_status(format!("Added vertex #{} (total {} vertices).", new_idx, total), false);
                }
            }
        }
        EditorButtonAction::RemovePolygonVertex => {
            let Some(sel) = state.selected else { return };
            if !matches!(sel.category, EditorCategory::ElevationZone | EditorCategory::ElevationVertex) {
                state.set_status("Select an ElevationZone or ElevationVertex first.", true);
                return;
            }
            if let Some(z) = state.config.map.elevation_zones.get(sel.index) {
                if z.vertices.len() <= 3 {
                    state.set_status("Polygon needs at least 3 vertices.", true);
                    return;
                }
            }
            state.push_undo();
            if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                let rem_idx = if sel.category == EditorCategory::ElevationVertex && sel.sub_index < z.vertices.len() {
                    sel.sub_index
                } else {
                    z.vertices.len() - 1
                };
                z.vertices.remove(rem_idx);
                let total = z.vertices.len();
                let is_depressed = z.elevation < -0.05;
                state.selected = Some(SelectionKey {
                    category: EditorCategory::ElevationZone,
                    index: sel.index,
                    sub_index: 0,
                });
                state.needs_scene_rebuild = true;
                if is_depressed {
                    state.needs_canyon_rebuild = true;
                }
                state.set_status(format!("Removed vertex (remaining {} vertices).", total), false);
            }
        }
        EditorButtonAction::ConvertPolygonShape(sides) => {
            let Some(sel) = state.selected else { return };
            if !matches!(sel.category, EditorCategory::ElevationZone | EditorCategory::ElevationVertex) {
                state.set_status("Select an ElevationZone or ElevationVertex first.", true);
                return;
            }
            state.push_undo();
            if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                let (cx, cz) = elevation_zone_centroid(&z.vertices);
                let avg_r = if z.vertices.is_empty() {
                    10.0
                } else {
                    let sum: f32 = z.vertices.iter().map(|&(vx, vz)| ((vx - cx).powi(2) + (vz - cz).powi(2)).sqrt()).sum();
                    (sum / z.vertices.len() as f32).clamp(3.0, 120.0)
                };
                z.vertices = build_regular_polygon_xz(cx, cz, avg_r, sides);
                let is_depressed = z.elevation < -0.05;
                state.selected = Some(SelectionKey {
                    category: EditorCategory::ElevationZone,
                    index: sel.index,
                    sub_index: 0,
                });
                state.needs_scene_rebuild = true;
                if is_depressed {
                    state.needs_canyon_rebuild = true;
                }
                state.set_status(format!("Converted polygon to {}-sided shape.", sides), false);
            }
        }
        EditorButtonAction::AdjustRoshanPit(field, delta) => {
            state.push_undo();
            let rp = &mut state.config.map.roshan_pit;
            match field {
                0 => rp.entrance_angle_deg = (rp.entrance_angle_deg + delta).rem_euclid(360.0),
                1 => rp.entrance_half_angle_deg = (rp.entrance_half_angle_deg + delta).clamp(0.0, 175.0),
                2 => rp.floor_thickness = ((rp.floor_thickness + delta) * 100.0).round() / 100.0,
                _ => rp.climb_enter_distance = ((rp.climb_enter_distance + delta) * 100.0).round() / 100.0,
            }
            rp.floor_thickness = rp.floor_thickness.clamp(0.06, 25.0);
            rp.climb_enter_distance = rp.climb_enter_distance.clamp(0.6, 25.0);
            let (ea, ha, ft, cd) = (
                rp.entrance_angle_deg,
                rp.entrance_half_angle_deg,
                rp.floor_thickness,
                rp.climb_enter_distance,
            );
            state.set_status(
                format!("RoshanPit: EntAng={:.1} deg, EntHalf={:.1} deg, FloorT={:.2}, ClimbDst={:.2}", ea, ha, ft, cd),
                false,
            );
        }
        EditorButtonAction::AdjustCanyon(field, delta) => {
            state.push_undo();
            match field {
                0 => state.config.map.canyon.water_y += delta,
                1 => state.config.map.canyon.floor_depth += delta,
                2 => state.config.map.canyon.base_half_width = (state.config.map.canyon.base_half_width + delta).clamp(4.0, 40.0),
                3 => state.config.map.canyon.center_basin_boost = (state.config.map.canyon.center_basin_boost + delta).clamp(0.0, 60.0),
                _ => state.config.map.canyon.meander_amplitude = (state.config.map.canyon.meander_amplitude + delta).clamp(0.0, 50.0),
            }
            state.needs_canyon_rebuild = true;
            state.set_status("Rebuilt canyon & river live.", false);
        }
    }
}

fn mirror_id_name(id: &str, state: &EditorState) -> String {
    let swapped = if id.contains("dawn") {
        id.replace("dawn", "dusk")
    } else if id.contains("dusk") {
        id.replace("dusk", "dawn")
    } else {
        format!("{}_mirror", id)
    };
    let used = state.collect_all_ids();
    if !used.contains(&swapped) {
        swapped
    } else {
        state.next_unique_id(&swapped)
    }
}

fn duplicate_or_mirror_selected(state: &mut EditorState, mirror_x: bool) {
    let Some(sel) = state.selected else { return };
    state.push_undo();
    let mut new_sel = None;
    match sel.category {
        EditorCategory::Tree => {
            if let Some(mut item) = state.config.map.trees.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("tree_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                } else {
                    item.model_transform.location.0 += 4.0;
                }
                state.config.map.trees.push(item);
                let idx = state.config.map.trees.len() - 1;
                sync_tree_biome_for_index(&mut state.config, idx);
                new_sel = Some(SelectionKey { category: EditorCategory::Tree, index: idx, sub_index: 0 });
            }
        }
        EditorCategory::Mountain => {
            if let Some(mut item) = state.config.map.mountains.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("mtn_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                    item.model_transform.rotation.1 = (180.0 - item.model_transform.rotation.1).rem_euclid(360.0);
                } else {
                    item.model_transform.location.0 += 6.0;
                }
                state.config.map.mountains.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::Mountain, index: state.config.map.mountains.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::Obstacle => {
            if let Some(mut item) = state.config.obstacles.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("obs_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                    item.model_transform.rotation.1 = (-item.model_transform.rotation.1).rem_euclid(360.0);
                } else {
                    item.model_transform.location.0 += 4.0;
                }
                state.config.obstacles.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::Obstacle, index: state.config.obstacles.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::Pond => {
            if let Some(mut item) = state.config.map.ponds.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("pond_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                    item.model_transform.rotation.1 = (-item.model_transform.rotation.1).rem_euclid(360.0);
                } else {
                    item.model_transform.location.0 += 10.0;
                }
                state.config.map.ponds.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::Pond, index: state.config.map.ponds.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::Waterfall => {
            if let Some(mut item) = state.config.map.waterfalls.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("waterfall_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                    item.model_transform.rotation.1 = (-item.model_transform.rotation.1).rem_euclid(360.0);
                } else {
                    item.model_transform.location.0 += 6.0;
                }
                state.config.map.waterfalls.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::Waterfall, index: state.config.map.waterfalls.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::NeutralCamp => {
            if let Some(mut item) = state.config.neutral_camps.camps.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("camp_dup") };
                if mirror_x {
                    item.center.0 = -item.center.0;
                    item.team_side = match item.team_side {
                        TeamId::Dawn => TeamId::Dusk,
                        TeamId::Dusk => TeamId::Dawn,
                        TeamId::Neutral => TeamId::Neutral,
                    };
                } else {
                    item.center.0 += 8.0;
                }
                state.config.neutral_camps.camps.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::NeutralCamp, index: state.config.neutral_camps.camps.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::Turret => {
            if let Some(mut item) = state.config.map.turrets.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("turret_dup") };
                if mirror_x {
                    item.model_transform.location.0 = -item.model_transform.location.0;
                    item.model_transform.rotation.1 = (180.0 - item.model_transform.rotation.1).rem_euclid(360.0);
                    item.team = if item.team == TeamId::Dawn { TeamId::Dusk } else { TeamId::Dawn };
                } else {
                    item.model_transform.location.0 += 8.0;
                }
                state.config.map.turrets.push(item);
                new_sel = Some(SelectionKey { category: EditorCategory::Turret, index: state.config.map.turrets.len() - 1, sub_index: 0 });
            }
        }
        EditorCategory::ElevationZone | EditorCategory::ElevationVertex => {
            if let Some(mut item) = state.config.map.elevation_zones.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("elev_dup") };
                if mirror_x {
                    for v in &mut item.vertices {
                        v.0 = -v.0;
                    }
                    item.vertices.reverse();
                } else {
                    for v in &mut item.vertices {
                        v.0 += 6.0;
                    }
                }
                let is_depressed = item.elevation < -0.05;
                state.config.map.elevation_zones.push(item);
                let idx = state.config.map.elevation_zones.len() - 1;
                if is_depressed {
                    state.needs_canyon_rebuild = true;
                }
                new_sel = Some(SelectionKey { category: EditorCategory::ElevationZone, index: idx, sub_index: 0 });
            }
        }
        EditorCategory::CustomStair => {
            if let Some(mut item) = state.config.map.custom_stairs.get(sel.index).cloned() {
                item.id = if mirror_x { mirror_id_name(&item.id, state) } else { state.next_unique_id("stair_dup") };
                if mirror_x {
                    item.position.0 = -item.position.0;
                    item.yaw_deg = (-item.yaw_deg).rem_euclid(360.0);
                } else {
                    item.position.0 += 5.0;
                }
                state.config.map.custom_stairs.push(item);
                let idx = state.config.map.custom_stairs.len() - 1;
                new_sel = Some(SelectionKey { category: EditorCategory::CustomStair, index: idx, sub_index: 0 });
            }
        }
        _ => {
            state.set_status("Duplicate/Mirror is supported for Trees, Mountains, Obstacles, Waterfalls, Camps, Turrets, ElevationZones, Stairs.", true);
            return;
        }
    }
    if let Some(ns) = new_sel {
        state.selected = Some(ns);
        state.needs_scene_rebuild = true;
        state.set_status(if mirror_x { "Mirrored object across X axis." } else { "Duplicated selected object." }, false);
    }
}

fn delete_selected(state: &mut EditorState) {
    let Some(sel) = state.selected else { return };
    state.push_undo();
    let deleted = match sel.category {
        EditorCategory::Tree if sel.index < state.config.map.trees.len() => {
            state.config.map.trees.remove(sel.index); true
        }
        EditorCategory::Mountain if sel.index < state.config.map.mountains.len() => {
            state.config.map.mountains.remove(sel.index); true
        }
        EditorCategory::Obstacle if sel.index < state.config.obstacles.len() => {
            state.config.obstacles.remove(sel.index); true
        }
        EditorCategory::Waterfall if sel.index < state.config.map.waterfalls.len() => {
            state.config.map.waterfalls.remove(sel.index); true
        }
        EditorCategory::Pond if sel.index < state.config.map.ponds.len() => {
            state.config.map.ponds.remove(sel.index); true
        }
        EditorCategory::NeutralCamp if sel.index < state.config.neutral_camps.camps.len() => {
            state.config.neutral_camps.camps.remove(sel.index); true
        }
        EditorCategory::Turret if sel.index < state.config.map.turrets.len() => {
            state.config.map.turrets.remove(sel.index); true
        }
        EditorCategory::LaneWaypoint => {
            if let Some(l) = state.config.map.lanes.get_mut(sel.index) {
                if l.waypoints.len() > 2 && sel.sub_index < l.waypoints.len() {
                    l.waypoints.remove(sel.sub_index);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        EditorCategory::ElevationZone if sel.index < state.config.map.elevation_zones.len() => {
            let removed = state.config.map.elevation_zones.remove(sel.index);
            if removed.elevation < -0.05 {
                state.needs_canyon_rebuild = true;
            }
            true
        }
        EditorCategory::ElevationVertex => {
            if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                if z.vertices.len() > 3 && sel.sub_index < z.vertices.len() {
                    z.vertices.remove(sel.sub_index);
                    if z.elevation < -0.05 {
                        state.needs_canyon_rebuild = true;
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        EditorCategory::CustomStair if sel.index < state.config.map.custom_stairs.len() => {
            state.config.map.custom_stairs.remove(sel.index);
            true
        }
        _ => false,
    };
    if deleted {
        state.selected = None;
        state.needs_scene_rebuild = true;
        state.set_status("Deleted selected object.", false);
    } else {
        state.set_status("Core base structures (Fountain/Ancient/Barracks/Terrain) cannot be deleted.", true);
    }
}

fn editor_ui_button_interactions(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut btn_q: Query<(&Hovered, &EditorButtonAction, &mut BackgroundColor), With<UiButton>>,
    mut state: ResMut<EditorState>,
    mut cam_q: Query<&mut EditorCamera>,
    mut ent_q: Query<(&EditorMapEntity, &mut Transform)>,
) {
    let clicked = mouse_buttons.just_pressed(MouseButton::Left);
    let mut pending_action = None;

    for (hovered, action, mut bg) in btn_q.iter_mut() {
        let is_active_tool = matches!(action, EditorButtonAction::SetTool(m) if *m == state.tool)
            || matches!(action, EditorButtonAction::SetTab(t) if *t == state.inspector_tab);
        if hovered.get() {
            if matches!(action, EditorButtonAction::SaveConfig) {
                bg.0 = Color::srgba(0.16, 0.56, 0.32, 0.98);
            } else if matches!(action, EditorButtonAction::DeleteSelected) {
                bg.0 = Color::srgba(0.58, 0.14, 0.16, 0.98);
            } else {
                bg.0 = Color::srgba(0.24, 0.36, 0.54, 0.98);
            }
            if clicked {
                pending_action = Some(*action);
            }
        } else if is_active_tool {
            bg.0 = Color::srgba(0.20, 0.44, 0.72, 0.98);
        } else if matches!(action, EditorButtonAction::SaveConfig) {
            bg.0 = Color::srgba(0.10, 0.42, 0.24, 0.95);
        } else if matches!(action, EditorButtonAction::DeleteSelected) {
            bg.0 = Color::srgba(0.42, 0.10, 0.12, 0.95);
        } else {
            bg.0 = Color::srgba(0.12, 0.17, 0.25, 0.92);
        }
    }

    if let Some(act) = pending_action {
        execute_editor_action(act, &mut state, &mut cam_q, &mut ent_q);
    }
}

fn editor_keyboard_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<EditorState>,
    mut cam_q: Query<&mut EditorCamera>,
    mut ent_q: Query<(&EditorMapEntity, &mut Transform)>,
) {
    if state.active_input.is_some() || state.input_consumed_keys_this_frame {
        return;
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);

    if ctrl && keys.just_pressed(KeyCode::KeyS) {
        execute_editor_action(EditorButtonAction::SaveConfig, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if ctrl && keys.just_pressed(KeyCode::KeyZ) {
        execute_editor_action(EditorButtonAction::Undo, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if ctrl && keys.just_pressed(KeyCode::KeyY) {
        execute_editor_action(EditorButtonAction::Redo, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if ctrl && keys.just_pressed(KeyCode::KeyD) {
        execute_editor_action(EditorButtonAction::DuplicateSelected, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.tool = EditorToolMode::Select;
        state.selected = None;
        return;
    }
    if keys.just_pressed(KeyCode::Delete) || keys.just_pressed(KeyCode::Backspace) {
        execute_editor_action(EditorButtonAction::DeleteSelected, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if keys.just_pressed(KeyCode::KeyM) {
        execute_editor_action(EditorButtonAction::MirrorSelectedX, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        execute_editor_action(EditorButtonAction::CycleGridSnap, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if keys.just_pressed(KeyCode::KeyC) && !ctrl {
        execute_editor_action(EditorButtonAction::ToggleColliders, &mut state, &mut cam_q, &mut ent_q);
        return;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        if let Some(sel) = state.selected {
            if let Some(p) = get_selection_pos(&state.config, sel) {
                if let Ok(mut cam) = cam_q.single_mut() {
                    cam.focus = p;
                    cam.distance = cam.distance.min(55.0);
                }
            }
        }
        return;
    }

    let rot_step = if shift { 45.0 } else if alt { 1.0 } else { 15.0 };
    let scale_step = if shift { 1.0 } else if alt { 0.1 } else { 0.4 };
    let y_step = if shift { 2.0 } else if alt { 0.1 } else { 0.5 };

    if keys.just_pressed(KeyCode::KeyQ) {
        execute_editor_action(EditorButtonAction::AdjustRot(1, -rot_step), &mut state, &mut cam_q, &mut ent_q);
    }
    if keys.just_pressed(KeyCode::KeyE) {
        execute_editor_action(EditorButtonAction::AdjustRot(1, rot_step), &mut state, &mut cam_q, &mut ent_q);
    }
    if keys.just_pressed(KeyCode::KeyR) {
        execute_editor_action(EditorButtonAction::AdjustScale(3, -scale_step), &mut state, &mut cam_q, &mut ent_q);
    }
    if keys.just_pressed(KeyCode::KeyT) {
        execute_editor_action(EditorButtonAction::AdjustScale(3, scale_step), &mut state, &mut cam_q, &mut ent_q);
    }
    if keys.just_pressed(KeyCode::KeyU) || keys.just_pressed(KeyCode::PageUp) {
        execute_editor_action(EditorButtonAction::AdjustPos(1, y_step), &mut state, &mut cam_q, &mut ent_q);
    }
    if keys.just_pressed(KeyCode::KeyJ) || keys.just_pressed(KeyCode::PageDown) {
        execute_editor_action(EditorButtonAction::AdjustPos(1, -y_step), &mut state, &mut cam_q, &mut ent_q);
    }
}

// -----------------------------------------------------------------------------
// Live Scene & Canyon Rebuilds
// -----------------------------------------------------------------------------

fn editor_apply_rebuilds(
    mut commands: Commands,
    mut state: ResMut<EditorState>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut water_materials: ResMut<Assets<WaterSurfaceMaterial>>,
    mut pond_materials: ResMut<Assets<PondWaterMaterial>>,
    scene_q: Query<Entity, With<EditorSceneRoot>>,
    canyon_q: Query<Entity, Or<(With<EditorCanyonTerrainMesh>, With<EditorCanyonRiverMesh>)>>,
    lanes_q: Query<Entity, With<EditorLaneRoadMesh>>,
) {
    if state.needs_scene_rebuild {
        state.needs_scene_rebuild = false;
        state.needs_canyon_rebuild = false;
        state.needs_lanes_rebuild = false;
        for e in scene_q.iter() {
            commands.entity(e).despawn();
        }
        spawn_entire_map_scene(
            &mut commands,
            &state,
            &asset_server,
            &mut meshes,
            &mut materials,
            &mut water_materials,
            &mut pond_materials,
        );
    } else if state.needs_canyon_rebuild {
        state.needs_canyon_rebuild = false;
        for e in canyon_q.iter() {
            commands.entity(e).despawn();
        }
        if let Some(plat) = state
            .config
            .map
            .terrains
            .iter()
            .find(|p| p.id == "terrain_center_mid_strip")
        {
            spawn_canyon_meshes(
                &mut commands,
                &state,
                plat.size,
                plat.model_transform.location.1,
                plat.roughness,
                &mut meshes,
                &mut materials,
                &mut water_materials,
            );
        }
    } else if state.needs_lanes_rebuild {
        state.needs_lanes_rebuild = false;
        for e in lanes_q.iter() {
            commands.entity(e).despawn();
        }
        spawn_lane_road_meshes(&mut commands, &state.config, &mut meshes, &mut materials);
    }
}

// -----------------------------------------------------------------------------
// 3D Gizmos & Inspector UI Refresh
// -----------------------------------------------------------------------------

fn draw_wire_cuboid(gizmos: &mut Gizmos, center: Vec3, rot: Quat, half: Vec3, col: Color) {
    let corners = [
        Vec3::new(-half.x, -half.y, -half.z),
        Vec3::new( half.x, -half.y, -half.z),
        Vec3::new( half.x, -half.y,  half.z),
        Vec3::new(-half.x, -half.y,  half.z),
        Vec3::new(-half.x,  half.y, -half.z),
        Vec3::new( half.x,  half.y, -half.z),
        Vec3::new( half.x,  half.y,  half.z),
        Vec3::new(-half.x,  half.y,  half.z),
    ];
    let w: [Vec3; 8] = std::array::from_fn(|i| center + rot * corners[i]);
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (a, b) in edges {
        gizmos.line(w[a], w[b], col);
    }
}

fn draw_wire_cylinder(gizmos: &mut Gizmos, center: Vec3, radius: f32, half_h: f32, col: Color) {
    let iso_xz = Isometry3d::from_rotation(Quat::from_rotation_x(PI * 0.5));
    let top = center + Vec3::Y * half_h;
    let bot = center - Vec3::Y * half_h;
    gizmos.circle(Isometry3d::new(top, iso_xz.rotation), radius, col);
    gizmos.circle(Isometry3d::new(bot, iso_xz.rotation), radius, col);
    for k in 0..4 {
        let a = (k as f32) * (PI * 0.5);
        let off = Vec3::new(a.cos() * radius, 0.0, a.sin() * radius);
        gizmos.line(bot + off, top + off, col);
    }
}

fn draw_wire_ellipse(gizmos: &mut Gizmos, center: Vec3, rot: Quat, rx: f32, rz: f32, col: Color) {
    let segs = 40;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let p0 = center + rot * Vec3::new(a0.cos() * rx, 0.0, a0.sin() * rz);
        let p1 = center + rot * Vec3::new(a1.cos() * rx, 0.0, a1.sin() * rz);
        gizmos.line(p0, p1, col);
    }
}

fn editor_draw_gizmos(mut gizmos: Gizmos, state: Res<EditorState>) {
    let cfg = &state.config;
    let hx = cfg.map.map_dimensions.0 * 0.5;
    let hz = cfg.map.map_dimensions.1 * 0.5;

    // Map bounds rectangle
    let border_col = Color::srgba(0.95, 0.78, 0.22, 0.85);
    gizmos.line(Vec3::new(-hx, 0.4, -hz), Vec3::new(hx, 0.4, -hz), border_col);
    gizmos.line(Vec3::new(hx, 0.4, -hz), Vec3::new(hx, 0.4, hz), border_col);
    gizmos.line(Vec3::new(hx, 0.4, hz), Vec3::new(-hx, 0.4, hz), border_col);
    gizmos.line(Vec3::new(-hx, 0.4, hz), Vec3::new(-hx, 0.4, -hz), border_col);

    // Optional ground grid
    if state.show_grid {
        let step = 20.0;
        let gcol = Color::srgba(1.0, 1.0, 1.0, 0.08);
        let mut x = -hx;
        while x <= hx {
            gizmos.line(Vec3::new(x, 0.08, -hz), Vec3::new(x, 0.08, hz), gcol);
            x += step;
        }
        let mut z = -hz;
        while z <= hz {
            gizmos.line(Vec3::new(-hx, 0.08, z), Vec3::new(hx, 0.08, z), gcol);
            z += step;
        }
        // Center X=0 & Z=0 symmetry axes
        gizmos.line(Vec3::new(0.0, 0.25, -hz), Vec3::new(0.0, 0.25, hz), Color::srgba(0.3, 0.9, 1.0, 0.35));
        gizmos.line(Vec3::new(-hx, 0.25, 0.0), Vec3::new(hx, 0.25, 0.0), Color::srgba(0.3, 0.9, 1.0, 0.35));
    }

    // Lane polylines
    if state.show_lanes {
        for lane in &cfg.map.lanes {
            let col = match lane.lane {
                LaneId::Top => Color::srgb(0.32, 0.78, 1.0),
                LaneId::Mid => Color::srgb(1.0, 0.84, 0.25),
                LaneId::Bot => Color::srgb(0.88, 0.42, 1.0),
            };
            for win in lane.waypoints.windows(2) {
                gizmos.line(
                    Vec3::new(win[0].0, win[0].1 + 0.6, win[0].2),
                    Vec3::new(win[1].0, win[1].1 + 0.6, win[1].2),
                    col,
                );
            }
        }
    }

    // Turret / Fountain / Camp range rings
    if state.show_ranges {
        let iso_xz = Isometry3d::from_rotation(Quat::from_rotation_x(PI * 0.5));
        for t in &cfg.map.turrets {
            let p = t.model_transform.location_vec();
            let col = if t.team == TeamId::Dawn {
                Color::srgba(0.25, 0.95, 0.60, 0.32)
            } else {
                Color::srgba(0.95, 0.32, 0.28, 0.32)
            };
            gizmos.circle(Isometry3d::new(Vec3::new(p.x, p.y + 1.3, p.z), iso_xz.rotation), t.attack_range, col);
        }
        for c in &cfg.neutral_camps.camps {
            gizmos.circle(
                Isometry3d::new(Vec3::new(c.center.0, c.center.1 + 0.3, c.center.2), iso_xz.rotation),
                c.spawn_box_radius,
                Color::srgba(1.0, 0.82, 0.24, 0.45),
            );
        }
        for f in &cfg.map.fountains {
            let p = f.model_transform.location_vec();
            gizmos.circle(
                Isometry3d::new(Vec3::new(p.x, p.y + 0.4, p.z), iso_xz.rotation),
                f.heal_radius,
                Color::srgba(0.35, 0.90, 1.0, 0.45),
            );
        }
    }

    // Exact Physics Collision Wireframes (matches moba_shared physics bundles 1:1)
    if state.show_colliders {
        let sel_col = Color::srgb(1.0, 0.22, 0.92);
        // Mountains (exact rotated cuboid: mtn.size * 0.5 * scale)
        for (idx, m) in cfg.map.mountains.iter().enumerate() {
            let tf = apply_collider_offset(m.model_transform.to_transform(), m.collider_offset);
            let half = Vec3::new(
                m.size.0 * 0.5 * tf.scale.x,
                m.size.1 * 0.5 * tf.scale.y,
                m.size.2 * 0.5 * tf.scale.z,
            );
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Mountain, index: idx, sub_index: 0 });
            let col = if is_sel {
                sel_col
            } else if m.climbable {
                Color::srgba(0.25, 0.96, 0.52, 0.72)
            } else {
                Color::srgba(0.22, 0.84, 1.0, 0.58)
            };
            draw_wire_cuboid(&mut gizmos, tf.translation, tf.rotation, half, col);
        }
        // Obstacles (exact rotated cuboid: obs.size * 0.5 * scale)
        for (idx, o) in cfg.obstacles.iter().enumerate() {
            if o.size.0 <= 0.01 && o.size.1 <= 0.01 && o.size.2 <= 0.01 { continue; }
            let tf = apply_collider_offset(o.model_transform.to_transform(), o.collider_offset);
            let half = Vec3::new(
                o.size.0 * 0.5 * tf.scale.x,
                o.size.1 * 0.5 * tf.scale.y,
                o.size.2 * 0.5 * tf.scale.z,
            );
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Obstacle, index: idx, sub_index: 0 });
            let col = if is_sel {
                sel_col
            } else if o.can_vault {
                Color::srgba(0.86, 0.96, 0.22, 0.78)
            } else {
                Color::srgba(1.0, 0.52, 0.16, 0.72)
            };
            draw_wire_cuboid(&mut gizmos, tf.translation, tf.rotation, half, col);
        }
        // Trees (exact trunk cylinder: trunk_radius * max(sx,sz), trunk_height * 0.5 * sy)
        for (idx, tr) in cfg.map.trees.iter().enumerate() {
            let tf = apply_collider_offset(tr.model_transform.to_transform(), tr.collider_offset);
            let half_h = tr.trunk_height * 0.5 * tf.scale.y;
            let rad = tr.trunk_radius * tf.scale.x.max(tf.scale.z);
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Tree, index: idx, sub_index: 0 });
            let col = if is_sel { sel_col } else { Color::srgba(0.42, 0.96, 0.32, 0.50) };
            draw_wire_cylinder(&mut gizmos, tf.translation, rad, half_h, col);
        }
        // Barracks (exact barracks_physics_bundle center: y += half.y)
        for (idx, b) in cfg.map.barracks.iter().enumerate() {
            let tf = apply_collider_offset(game_synced_barracks_tf(b), b.collider_offset);
            let half = Vec3::new(b.size.0 * 0.5 * tf.scale.x, b.size.1 * 0.5 * tf.scale.y, b.size.2 * 0.5 * tf.scale.z);
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Barracks, index: idx, sub_index: 0 });
            let col = if is_sel { sel_col } else { Color::srgba(0.95, 0.72, 0.28, 0.65) };
            draw_wire_cuboid(&mut gizmos, tf.translation, tf.rotation, half, col);
        }
        // Turrets (exact turret_physics_bundle cylinder: y += half_h)
        for (idx, t) in cfg.map.turrets.iter().enumerate() {
            let tf = apply_collider_offset(game_synced_turret_tf(t), t.collider_offset);
            let half_h = t.height * 0.5 * tf.scale.y;
            let rad = t.base_radius * tf.scale.x.max(tf.scale.z);
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Turret, index: idx, sub_index: 0 });
            let col = if is_sel { sel_col } else { Color::srgba(0.98, 0.85, 0.35, 0.65) };
            draw_wire_cylinder(&mut gizmos, tf.translation, rad, half_h, col);
        }
        // Ancients (exact ancient_physics_bundle cuboid: y += half.y)
        for (idx, a) in cfg.map.ancients.iter().enumerate() {
            let tf = apply_collider_offset(game_synced_ancient_tf(a), a.collider_offset);
            let half = Vec3::new(
                a.base_size.0 * 0.5 * tf.scale.x,
                a.base_size.1 * 0.5 * tf.scale.y,
                a.base_size.2 * 0.5 * tf.scale.z,
            );
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Ancient, index: idx, sub_index: 0 });
            let col = if is_sel { sel_col } else { Color::srgba(0.45, 0.95, 0.95, 0.70) };
            draw_wire_cuboid(&mut gizmos, tf.translation, tf.rotation, half, col);
        }
        // Ponds (exact swim ellipse at water surface)
        for (idx, p) in cfg.map.ponds.iter().enumerate() {
            let tf = p.model_transform.to_transform();
            let rx = (p.radius_x * tf.scale.x.abs()).max(0.5);
            let rz = (p.radius_z * tf.scale.z.abs()).max(0.5);
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::Pond, index: idx, sub_index: 0 });
            let col = if is_sel { sel_col } else { Color::srgba(0.12, 0.98, 0.76, 0.85) };
            draw_wire_ellipse(&mut gizmos, tf.translation + Vec3::Y * 0.25, tf.rotation, rx, rz, col);
        }
        // Roshan Pit (exact ring wall + entrance opening + floor thickness with collider_offset)
        if cfg.map.roshan_pit.enabled {
            let rp = &cfg.map.roshan_pit;
            let tf = apply_collider_offset(rp.model_transform.to_transform(), rp.collider_offset);
            let base = tf.translation;
            let rot = tf.rotation;
            let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::RoshanPit, index: 0, sub_index: 0 });
            let wall_col = if is_sel { sel_col } else { Color::srgba(1.0, 0.56, 0.18, 0.85) };
            let ent_col = Color::srgba(0.22, 0.98, 0.48, 0.90);
            let floor_col = Color::srgba(0.35, 0.80, 1.0, 0.55);

            let out_r = rp.outer_radius.max(0.5);
            let in_r = rp.inner_radius.clamp(0.1, out_r);
            let h = rp.wall_height.max(0.1);
            let half_gap = rp.entrance_half_angle_deg.clamp(0.0, 179.0);
            let solid_start = (rp.entrance_angle_deg + half_gap).to_radians();
            let solid_sweep = (360.0 - 2.0 * half_gap).max(0.0).to_radians();
            let segs = 36usize;

            let pt = |ang: f32, r: f32, y_off: f32| -> Vec3 {
                base + rot * Vec3::new(ang.cos() * r, y_off, ang.sin() * r)
            };

            // Solid wall arc (outer + inner, bottom + top, plus vertical pillars)
            for i in 0..segs {
                let a0 = solid_start + (i as f32 / segs as f32) * solid_sweep;
                let a1 = solid_start + ((i + 1) as f32 / segs as f32) * solid_sweep;
                gizmos.line(pt(a0, out_r, 0.0), pt(a1, out_r, 0.0), wall_col);
                gizmos.line(pt(a0, out_r, h), pt(a1, out_r, h), wall_col);
                gizmos.line(pt(a0, in_r, 0.0), pt(a1, in_r, 0.0), wall_col);
                gizmos.line(pt(a0, in_r, h), pt(a1, in_r, h), wall_col);
                if i % 6 == 0 {
                    gizmos.line(pt(a0, out_r, 0.0), pt(a0, out_r, h), wall_col);
                    gizmos.line(pt(a0, in_r, 0.0), pt(a0, in_r, h), wall_col);
                    gizmos.line(pt(a0, in_r, h), pt(a0, out_r, h), wall_col);
                }
            }
            // Entrance jamb caps at both ends of the solid arc
            for &end_ang in &[solid_start, solid_start + solid_sweep] {
                gizmos.line(pt(end_ang, in_r, 0.0), pt(end_ang, out_r, 0.0), ent_col);
                gizmos.line(pt(end_ang, in_r, h), pt(end_ang, out_r, h), ent_col);
                gizmos.line(pt(end_ang, in_r, 0.0), pt(end_ang, in_r, h), ent_col);
                gizmos.line(pt(end_ang, out_r, 0.0), pt(end_ang, out_r, h), ent_col);
            }
            // Entrance doorway indicator arc
            if half_gap > 0.5 {
                let ent_start = (rp.entrance_angle_deg - half_gap).to_radians();
                let ent_sweep = (2.0 * half_gap).to_radians();
                let ent_segs = 10usize;
                for i in 0..ent_segs {
                    let a0 = ent_start + (i as f32 / ent_segs as f32) * ent_sweep;
                    let a1 = ent_start + ((i + 1) as f32 / ent_segs as f32) * ent_sweep;
                    gizmos.line(pt(a0, in_r, 0.15), pt(a1, in_r, 0.15), ent_col);
                    gizmos.line(pt(a0, out_r, 0.15), pt(a1, out_r, 0.15), ent_col);
                }
                let mid_ang = rp.entrance_angle_deg.to_radians();
                gizmos.arrow(pt(mid_ang, in_r * 0.65, 0.35), pt(mid_ang, out_r + 2.5, 0.35), ent_col);
            }
            // Floor thickness bottom ring
            draw_wire_ellipse(&mut gizmos, base + rot * Vec3::new(0.0, -rp.floor_thickness, 0.0), rot, out_r, out_r, floor_col);
        }
    }

    // Always draw ElevationZone polygon outlines & CustomStair direction arrows so editing is effortless
    for (zidx, z) in cfg.map.elevation_zones.iter().enumerate() {
        let n = z.vertices.len();
        if n < 3 {
            continue;
        }
        let is_sel = matches!(
            state.selected,
            Some(SelectionKey { category: EditorCategory::ElevationZone | EditorCategory::ElevationVertex, index, .. }) if index == zidx
        );
        let col = if is_sel {
            Color::srgb(1.0, 0.92, 0.15)
        } else if z.elevation >= 0.0 {
            Color::srgba(0.25, 0.95, 0.45, 0.85)
        } else {
            Color::srgba(1.0, 0.45, 0.18, 0.85)
        };
        let top_y = z.elevation + 0.12;
        for i in 0..n {
            let a = z.vertices[i];
            let b = z.vertices[(i + 1) % n];
            gizmos.line(Vec3::new(a.0, top_y, a.1), Vec3::new(b.0, top_y, b.1), col);
            gizmos.line(Vec3::new(a.0, 0.05, a.1), Vec3::new(a.0, top_y, a.1), col.with_alpha(0.55));
        }
    }
    for (sidx, s) in cfg.map.custom_stairs.iter().enumerate() {
        let is_sel = state.selected == Some(SelectionKey { category: EditorCategory::CustomStair, index: sidx, sub_index: 0 });
        let col = if is_sel { Color::srgb(1.0, 0.92, 0.15) } else { Color::srgba(0.35, 0.85, 1.0, 0.85) };
        let rot = Quat::from_rotation_y(s.yaw_deg.to_radians());
        let base = Vec3::new(s.position.0, s.position.1, s.position.2);
        let hw = s.width * 0.5;
        let hl = s.length * 0.5;
        let p_bl = base + rot * Vec3::new(-hw, 0.1, -hl);
        let p_br = base + rot * Vec3::new(hw, 0.1, -hl);
        let p_tl = base + rot * Vec3::new(-hw, s.height + 0.1, hl);
        let p_tr = base + rot * Vec3::new(hw, s.height + 0.1, hl);
        gizmos.line(p_bl, p_br, col);
        gizmos.line(p_br, p_tr, col);
        gizmos.line(p_tr, p_tl, col);
        gizmos.line(p_tl, p_bl, col);
        let a_start = base + rot * Vec3::new(0.0, 0.35, -hl * 0.7);
        let a_end = base + rot * Vec3::new(0.0, s.height + 0.35, hl * 0.7);
        gizmos.arrow(a_start, a_end, col);
    }

    // Selected object highlight gizmo
    if let Some(sel) = state.selected {
        if let Some(pos) = get_selection_pos(cfg, sel) {
            let iso_xz = Isometry3d::from_rotation(Quat::from_rotation_x(PI * 0.5));
            gizmos.circle(Isometry3d::new(pos + Vec3::Y * 0.4, iso_xz.rotation), 4.5, Color::srgb(1.0, 0.92, 0.15));
            gizmos.circle(Isometry3d::new(pos + Vec3::Y * 0.4, iso_xz.rotation), 6.2, Color::srgba(1.0, 0.62, 0.10, 0.65));
            // XYZ axis arrows
            gizmos.arrow(pos, pos + Vec3::X * 9.0, Color::srgb(1.0, 0.25, 0.25));
            gizmos.arrow(pos, pos + Vec3::Y * 9.0, Color::srgb(0.25, 1.0, 0.35));
            gizmos.arrow(pos, pos + Vec3::Z * 9.0, Color::srgb(0.25, 0.55, 1.0));
        }
    }
}

fn editor_update_inspector_ui(
    state: Res<EditorState>,
    mut header_q: Query<&mut Text, (With<EditorHeaderText>, Without<EditorInspectorText>, Without<EditorStatusText>)>,
    mut info_q: Query<&mut Text, (With<EditorInspectorText>, Without<EditorHeaderText>, Without<EditorStatusText>)>,
    mut status_q: Query<(&mut Text, &mut TextColor), (With<EditorStatusText>, Without<EditorHeaderText>, Without<EditorInspectorText>)>,
    mut roshan_sec_q: Query<&mut Node, With<RoshanPitControlsSection>>,
) {
    let show_roshan_sec = state.inspector_tab == InspectorTab::Object
        && state.selected.is_some_and(|s| s.category == EditorCategory::RoshanPit);
    for mut node in &mut roshan_sec_q {
        node.display = if show_roshan_sec { Display::Flex } else { Display::None };
    }
    if let Ok((mut st, mut sc)) = status_q.single_mut() {
        let dirty_tag = if state.dirty { " [UNSAVED]" } else { " [SAVED]" };
        st.0 = format!("{}{}", state.status_message, dirty_tag);
        sc.0 = if state.status_is_error {
            Color::srgb(1.0, 0.42, 0.42)
        } else {
            Color::srgb(0.75, 0.96, 0.80)
        };
    }

    let Ok(mut header) = header_q.single_mut() else { return };
    let Ok(mut info) = info_q.single_mut() else { return };

    if state.inspector_tab == InspectorTab::Canyon {
        let c = &state.config.map.canyon;
        header.0 = "CANYON & RIVER SETTINGS".to_string();
        info.0 = format!(
            "Start: ({:.1}, {:.1})  End: ({:.1}, {:.1})\nWater Y: {:.2} | Floor: {:.2}\nBase Half Width: {:.2}\nCenter Basin Boost: {:.2}\nMeander Amp: {:.2}\nGrid Res: {}x{} | Map: {:.0}x{:.0}",
            c.start_corner.0, c.start_corner.1,
            c.end_corner.0, c.end_corner.1,
            c.water_y, c.floor_depth,
            c.base_half_width,
            c.center_basin_boost,
            c.meander_amplitude,
            c.grid_resolution.0, c.grid_resolution.1,
            state.config.map.map_dimensions.0, state.config.map.map_dimensions.1
        );
        return;
    }

    let Some(sel) = state.selected else {
        header.0 = format!("Tool: {} | Snap: {:.0}", state.tool.label(), state.grid_snap);
        info.0 = format!(
            "Trees: {} | Mountains: {} | Obstacles: {}\nTurrets: {} | Camps: {} | Waterfalls: {}\nClick any object to select & drag.\nOr pick a '+ ...' tool above and click ground.",
            state.config.map.trees.len(),
            state.config.map.mountains.len(),
            state.config.obstacles.len(),
            state.config.map.turrets.len(),
            state.config.neutral_camps.camps.len(),
            state.config.map.waterfalls.len()
        );
        return;
    };

    header.0 = format!("{} [#{}]", sel.category.label(), sel.index);
    let cfg = &state.config;
    info.0 = match sel.category {
        EditorCategory::Tree => cfg.map.trees.get(sel.index).map(|t| {
            format!(
                "ID: {}\nModel: {}\nSize: {:?}\nPos: ({:.2}, {:.2}, {:.2})\nRot: ({:.1}, {:.1}, {:.1})\nScale: ({:.2}, {:.2}, {:.2})",
                t.id, t.model_path, t.tree_size,
                t.model_transform.location.0, t.model_transform.location.1, t.model_transform.location.2,
                t.model_transform.rotation.0, t.model_transform.rotation.1, t.model_transform.rotation.2,
                t.model_transform.scale.0, t.model_transform.scale.1, t.model_transform.scale.2
            )
        }).unwrap_or_default(),
        EditorCategory::Mountain => cfg.map.mountains.get(sel.index).map(|m| {
            format!(
                "ID: {}\nModel: {}\nClimbable: {}\nPos: ({:.1}, {:.1}, {:.1}) | Yaw: {:.1}\nScale: ({:.1}, {:.1}, {:.1})\nColSize: ({:.2}, {:.2}, {:.2}) -> World: ({:.1}, {:.1}, {:.1})",
                m.id, m.model_path, m.climbable,
                m.model_transform.location.0, m.model_transform.location.1, m.model_transform.location.2, m.model_transform.rotation.1,
                m.model_transform.scale.0, m.model_transform.scale.1, m.model_transform.scale.2,
                m.size.0, m.size.1, m.size.2,
                m.size.0 * m.model_transform.scale.0.abs(), m.size.1 * m.model_transform.scale.1.abs(), m.size.2 * m.model_transform.scale.2.abs()
            )
        }).unwrap_or_default(),
        EditorCategory::Obstacle => cfg.obstacles.get(sel.index).map(|o| {
            format!(
                "ID: {}\nModel: {}\nKind: {:?} | Vault: {}\nPos: ({:.1}, {:.1}, {:.1}) | Yaw: {:.1}\nScale: ({:.1}, {:.1}, {:.1})\nColSize: ({:.2}, {:.2}, {:.2}) -> World: ({:.1}, {:.1}, {:.1})",
                o.id, o.model_path, o.kind, o.can_vault,
                o.model_transform.location.0, o.model_transform.location.1, o.model_transform.location.2, o.model_transform.rotation.1,
                o.model_transform.scale.0, o.model_transform.scale.1, o.model_transform.scale.2,
                o.size.0, o.size.1, o.size.2,
                o.size.0 * o.model_transform.scale.0.abs(), o.size.1 * o.model_transform.scale.1.abs(), o.size.2 * o.model_transform.scale.2.abs()
            )
        }).unwrap_or_default(),
        EditorCategory::Pond => cfg.map.ponds.get(sel.index).map(|p| {
            format!(
                "ID: {}\nSwim Radius X/Z: ({:.1}, {:.1}) | Depth: {:.2}\nKoi: {} | Lily: {:.2} | Ripple: {:.1}\nPos: ({:.2}, {:.2}, {:.2}) | Yaw: {:.1}",
                p.id, p.radius_x, p.radius_z, p.depth,
                p.koi_count, p.lily_density, p.ripple_speed,
                p.model_transform.location.0, p.model_transform.location.1, p.model_transform.location.2, p.model_transform.rotation.1
            )
        }).unwrap_or_default(),
        EditorCategory::Waterfall => cfg.map.waterfalls.get(sel.index).map(|w| {
            format!(
                "ID: {}\nModel: {}\nSize: ({:.1}, {:.1}, {:.1})\nPos: ({:.2}, {:.2}, {:.2})\nRot: ({:.1}, {:.1}, {:.1})",
                w.id, w.model_path, w.size.0, w.size.1, w.size.2,
                w.model_transform.location.0, w.model_transform.location.1, w.model_transform.location.2,
                w.model_transform.rotation.0, w.model_transform.rotation.1, w.model_transform.rotation.2
            )
        }).unwrap_or_default(),
        EditorCategory::Turret => cfg.map.turrets.get(sel.index).map(|t| {
            let sx = t.model_transform.scale.0.abs();
            let sy = t.model_transform.scale.1.abs();
            let sz = t.model_transform.scale.2.abs();
            format!(
                "ID: {}\nTeam: {:?} | Lane: {:?} | T{}\nPos: ({:.1}, {:.1}, {:.1}) | Yaw: {:.1}\nScale: ({:.1}, {:.1}, {:.1})\nCol Rad/H: ({:.2}, {:.2}) -> World: (R={:.1}, H={:.1})",
                t.id, t.team, t.lane, t.tier,
                t.model_transform.location.0, t.model_transform.location.1, t.model_transform.location.2, t.model_transform.rotation.1,
                sx, sy, sz,
                t.base_radius, t.height,
                t.base_radius * sx.max(sz), t.height * sy
            )
        }).unwrap_or_default(),
        EditorCategory::Barracks => cfg.map.barracks.get(sel.index).map(|b| {
            let sx = b.model_transform.scale.0.abs();
            let sy = b.model_transform.scale.1.abs();
            let sz = b.model_transform.scale.2.abs();
            format!(
                "ID: {}\nTeam: {:?} | Lane: {:?} | {:?}\nPos: ({:.1}, {:.1}, {:.1}) | Yaw: {:.1}\nScale: ({:.1}, {:.1}, {:.1})\nColSize: ({:.2}, {:.2}, {:.2}) -> World: ({:.1}, {:.1}, {:.1})",
                b.id, b.team, b.lane, b.kind,
                b.model_transform.location.0, b.model_transform.location.1, b.model_transform.location.2, b.model_transform.rotation.1,
                sx, sy, sz,
                b.size.0, b.size.1, b.size.2,
                b.size.0 * sx, b.size.1 * sy, b.size.2 * sz
            )
        }).unwrap_or_default(),
        EditorCategory::Ancient => cfg.map.ancients.get(sel.index).map(|a| {
            let sx = a.model_transform.scale.0.abs();
            let sy = a.model_transform.scale.1.abs();
            let sz = a.model_transform.scale.2.abs();
            format!(
                "ID: {}\nTeam: {:?}\nPos: ({:.1}, {:.1}, {:.1}) | Yaw: {:.1}\nScale: ({:.1}, {:.1}, {:.1})\nColSize: ({:.2}, {:.2}, {:.2}) -> World: ({:.1}, {:.1}, {:.1})",
                a.id, a.team,
                a.model_transform.location.0, a.model_transform.location.1, a.model_transform.location.2, a.model_transform.rotation.1,
                sx, sy, sz,
                a.base_size.0, a.base_size.1, a.base_size.2,
                a.base_size.0 * sx, a.base_size.1 * sy, a.base_size.2 * sz
            )
        }).unwrap_or_default(),
        EditorCategory::NeutralCamp => cfg.neutral_camps.camps.get(sel.index).map(|c| {
            format!(
                "ID: {}\nTeam: {:?} | Radius: {:.1}\nCenter: ({:.2}, {:.2}, {:.2})\nCreeps: {:?}",
                c.id, c.team_side, c.spawn_box_radius,
                c.center.0, c.center.1, c.center.2, c.creep_type_ids
            )
        }).unwrap_or_default(),
        EditorCategory::LaneWaypoint => cfg.map.lanes.get(sel.index).and_then(|l| {
            l.waypoints.get(sel.sub_index).map(|w| {
                format!(
                    "Lane: {} ({:?})\nWaypoint #{} of {}\nPos: ({:.2}, {:.2}, {:.2})",
                    l.id, l.lane, sel.sub_index, l.waypoints.len(), w.0, w.1, w.2
                )
            })
        }).unwrap_or_default(),
        EditorCategory::ElevationZone => cfg.map.elevation_zones.get(sel.index).map(|z| {
            let (cx, cz) = elevation_zone_centroid(&z.vertices);
            let kind = if z.elevation >= 0.0 { "High Ground" } else { "Low Ground" };
            format!(
                "ID: {} ({})\nElevation (Pos Y): {:+.2}m | Vertices: {}\nCenter: ({:.2}, {:.2})\nDrag blue spheres to reshape, or use +VTX / -VTX / RECT / HEX / OCT",
                z.id, kind, z.elevation, z.vertices.len(), cx, cz
            )
        }).unwrap_or_default(),
        EditorCategory::ElevationVertex => cfg.map.elevation_zones.get(sel.index).and_then(|z| {
            z.vertices.get(sel.sub_index).map(|&(vx, vz)| {
                format!(
                    "Zone: {} | Vertex #{} of {}\nVertex XZ: ({:.2}, {:.2}) | Zone Elev (Pos Y): {:+.2}m\nUse +VTX to split edge or -VTX / Del to remove vertex",
                    z.id, sel.sub_index, z.vertices.len(), vx, vz, z.elevation
                )
            })
        }).unwrap_or_default(),
        EditorCategory::CustomStair => cfg.map.custom_stairs.get(sel.index).map(|s| {
            if s.model_path.trim().is_empty() {
                format!(
                    "ID: {} (Walkable Stair)\nModel: Procedural (Bevy) [< MODEL / MODEL >]\nBase Pos: ({:.2}, {:.2}, {:.2}) | Yaw: {:.1}\nCol X/Y/Z = W:{:.1} H:{:.1} L:{:.1} | ColOff X = Steps:{}",
                    s.id, s.position.0, s.position.1, s.position.2, s.yaw_deg, s.width, s.height, s.length, s.step_count
                )
            } else {
                format!(
                    "ID: {} (Walkable Stair)\nModel: {}\nBase Pos: ({:.2}, {:.2}, {:.2}) | Yaw: {:.1} (ModelOff: {:.0})\nScale: ({:.2}, {:.2}, {:.2}) | Offset: ({:.2}, {:.2}, {:.2})\nCol X/Y/Z = W:{:.1} H:{:.1} L:{:.1}",
                    s.id, s.model_path,
                    s.position.0, s.position.1, s.position.2, s.yaw_deg, s.model_yaw_offset_deg,
                    s.model_scale.0, s.model_scale.1, s.model_scale.2,
                    s.model_offset.0, s.model_offset.1, s.model_offset.2,
                    s.width, s.height, s.length
                )
            }
        }).unwrap_or_default(),
        EditorCategory::RoshanPit => {
            let rp = &cfg.map.roshan_pit;
            let model_label = if rp.model_path.trim().is_empty() {
                "Procedural Cylinder"
            } else {
                rp.model_path.as_str()
            };
            format!(
                "ID: {} | OcclusionFade: {}\nModel: {} [< MODEL / MODEL >]\nPos: ({:.2}, {:.2}, {:.2}) | Yaw: {:.1}\nScale: ({:.2}, {:.2}, {:.2})\nCol X/Y/Z = OutR:{:.2} | WallH:{:.2} | InR:{:.2}\nColOff: ({:.2}, {:.2}, {:.2})\nEntAng:{:.1} | Half:{:.1} | FloorT:{:.2} | Climb:{:.2}",
                rp.id, rp.occlusion_fade_enabled, model_label,
                rp.model_transform.location.0, rp.model_transform.location.1, rp.model_transform.location.2,
                rp.model_transform.rotation.1,
                rp.model_transform.scale.0, rp.model_transform.scale.1, rp.model_transform.scale.2,
                rp.outer_radius, rp.wall_height, rp.inner_radius,
                rp.collider_offset.0, rp.collider_offset.1, rp.collider_offset.2,
                rp.entrance_angle_deg, rp.entrance_half_angle_deg, rp.floor_thickness, rp.climb_enter_distance
            )
        }
        _ => {
            if let Some(p) = get_selection_pos(cfg, sel) {
                format!("Pos: ({:.2}, {:.2}, {:.2})", p.x, p.y, p.z)
            } else {
                String::new()
            }
        }
    };
}


// -----------------------------------------------------------------------------
// Editable Numeric Input Fields (Live Display + Direct Keyboard Entry)
// -----------------------------------------------------------------------------

fn get_selection_transform_ref(cfg: &GameConfig, key: SelectionKey) -> Option<&ModelTransformConfig> {
    match key.category {
        EditorCategory::Tree => cfg.map.trees.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Mountain => cfg.map.mountains.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Waterfall => cfg.map.waterfalls.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Pond => cfg.map.ponds.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Turret => cfg.map.turrets.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Barracks => cfg.map.barracks.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Fountain => cfg.map.fountains.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Ancient => cfg.map.ancients.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Obstacle => cfg.obstacles.get(key.index).map(|x| &x.model_transform),
        EditorCategory::Terrain => cfg.map.terrains.get(key.index).map(|x| &x.model_transform),
        EditorCategory::RoshanPit => Some(&cfg.map.roshan_pit.model_transform),
        EditorCategory::EntranceStair => cfg.map.lanes.get(key.index).map(|l| {
            if key.sub_index == 0 {
                &l.dawn_entrance_stair.model_transform
            } else {
                &l.dusk_entrance_stair.model_transform
            }
        }),
        EditorCategory::NeutralCamp
        | EditorCategory::SwingPoint
        | EditorCategory::LaneWaypoint
        | EditorCategory::ElevationZone
        | EditorCategory::ElevationVertex
        | EditorCategory::CustomStair => None,
    }
}

fn get_numeric_field_value(
    cfg: &GameConfig,
    sel_opt: Option<SelectionKey>,
    field: NumericFieldId,
) -> Option<f32> {
    match field {
        NumericFieldId::CanyonWidth => return Some(cfg.map.canyon.base_half_width),
        NumericFieldId::CanyonBasin => return Some(cfg.map.canyon.center_basin_boost),
        NumericFieldId::CanyonMeander => return Some(cfg.map.canyon.meander_amplitude),
        NumericFieldId::CanyonWaterY => return Some(cfg.map.canyon.water_y),
        NumericFieldId::RoshanEntAngle => return Some(cfg.map.roshan_pit.entrance_angle_deg),
        NumericFieldId::RoshanEntHalfAngle => return Some(cfg.map.roshan_pit.entrance_half_angle_deg),
        NumericFieldId::RoshanFloorThick => return Some(cfg.map.roshan_pit.floor_thickness),
        NumericFieldId::RoshanClimbDist => return Some(cfg.map.roshan_pit.climb_enter_distance),
        _ => {}
    }
    let sel = sel_opt?;
    match field {
        NumericFieldId::PosX => get_selection_pos(cfg, sel).map(|p| p.x),
        NumericFieldId::PosY => get_selection_pos(cfg, sel).map(|p| p.y),
        NumericFieldId::PosZ => get_selection_pos(cfg, sel).map(|p| p.z),
        NumericFieldId::Yaw => {
            if sel.category == EditorCategory::CustomStair {
                cfg.map.custom_stairs.get(sel.index).map(|s| s.yaw_deg)
            } else {
                get_selection_transform_ref(cfg, sel).map(|t| t.rotation.1)
            }
        }
        NumericFieldId::Pitch => get_selection_transform_ref(cfg, sel).map(|t| t.rotation.0),
        NumericFieldId::ScaleUniform => {
            if sel.category == EditorCategory::NeutralCamp {
                cfg.neutral_camps.camps.get(sel.index).map(|c| c.spawn_box_radius)
            } else if sel.category == EditorCategory::CustomStair {
                cfg.map.custom_stairs.get(sel.index).map(|s| {
                    if s.model_path.trim().is_empty() { s.width } else { s.model_scale.0 }
                })
            } else {
                get_selection_transform_ref(cfg, sel).map(|t| t.scale.0)
            }
        }
        NumericFieldId::ScaleY => {
            if sel.category == EditorCategory::CustomStair {
                cfg.map.custom_stairs.get(sel.index).map(|s| {
                    if s.model_path.trim().is_empty() { s.height } else { s.model_scale.1 }
                })
            } else {
                get_selection_transform_ref(cfg, sel).map(|t| t.scale.1)
            }
        }
        NumericFieldId::ColX => match sel.category {
            EditorCategory::Mountain => cfg.map.mountains.get(sel.index).map(|m| m.size.0),
            EditorCategory::Obstacle => cfg.obstacles.get(sel.index).map(|o| o.size.0),
            EditorCategory::Tree => cfg.map.trees.get(sel.index).map(|t| t.trunk_radius),
            EditorCategory::Barracks => cfg.map.barracks.get(sel.index).map(|b| b.size.0),
            EditorCategory::Ancient => cfg.map.ancients.get(sel.index).map(|a| a.base_size.0),
            EditorCategory::Turret => cfg.map.turrets.get(sel.index).map(|t| t.base_radius),
            EditorCategory::Pond => cfg.map.ponds.get(sel.index).map(|p| p.radius_x),
            EditorCategory::Waterfall => cfg.map.waterfalls.get(sel.index).map(|w| w.size.0),
            EditorCategory::CustomStair => cfg.map.custom_stairs.get(sel.index).map(|s| s.width),
            EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.outer_radius),
            _ => None,
        },
        NumericFieldId::ColY => match sel.category {
            EditorCategory::Mountain => cfg.map.mountains.get(sel.index).map(|m| m.size.1),
            EditorCategory::Obstacle => cfg.obstacles.get(sel.index).map(|o| o.size.1),
            EditorCategory::Tree => cfg.map.trees.get(sel.index).map(|t| t.trunk_height),
            EditorCategory::Barracks => cfg.map.barracks.get(sel.index).map(|b| b.size.1),
            EditorCategory::Ancient => cfg.map.ancients.get(sel.index).map(|a| a.base_size.1),
            EditorCategory::Turret => cfg.map.turrets.get(sel.index).map(|t| t.height),
            EditorCategory::Pond => cfg.map.ponds.get(sel.index).map(|p| p.depth),
            EditorCategory::Waterfall => cfg.map.waterfalls.get(sel.index).map(|w| w.size.1),
            EditorCategory::CustomStair => cfg.map.custom_stairs.get(sel.index).map(|s| s.height),
            EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.wall_height),
            _ => None,
        },
        NumericFieldId::ColZ => match sel.category {
            EditorCategory::Mountain => cfg.map.mountains.get(sel.index).map(|m| m.size.2),
            EditorCategory::Obstacle => cfg.obstacles.get(sel.index).map(|o| o.size.2),
            EditorCategory::Tree => cfg.map.trees.get(sel.index).map(|t| t.trunk_radius),
            EditorCategory::Barracks => cfg.map.barracks.get(sel.index).map(|b| b.size.2),
            EditorCategory::Ancient => cfg.map.ancients.get(sel.index).map(|a| a.base_size.2),
            EditorCategory::Turret => cfg.map.turrets.get(sel.index).map(|t| t.base_radius),
            EditorCategory::Pond => cfg.map.ponds.get(sel.index).map(|p| p.radius_z),
            EditorCategory::Waterfall => cfg.map.waterfalls.get(sel.index).map(|w| w.size.2),
            EditorCategory::CustomStair => cfg.map.custom_stairs.get(sel.index).map(|s| s.length),
            EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.inner_radius),
            _ => None,
        },
        NumericFieldId::ColOffX | NumericFieldId::ColOffY | NumericFieldId::ColOffZ => {
            if sel.category == EditorCategory::CustomStair {
                return cfg.map.custom_stairs.get(sel.index).and_then(|s| {
                    if !s.model_path.trim().is_empty() {
                        match field {
                            NumericFieldId::ColOffX => Some(s.model_offset.0),
                            NumericFieldId::ColOffY => Some(s.model_offset.1),
                            _ => Some(s.model_offset.2),
                        }
                    } else if field == NumericFieldId::ColOffX {
                        Some(s.step_count as f32)
                    } else {
                        None
                    }
                });
            }
            let off = match sel.category {
                EditorCategory::Mountain => cfg.map.mountains.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::Obstacle => cfg.obstacles.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::Tree => cfg.map.trees.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::Turret => cfg.map.turrets.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::Barracks => cfg.map.barracks.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::Ancient => cfg.map.ancients.get(sel.index).map(|x| x.collider_offset),
                EditorCategory::RoshanPit => Some(cfg.map.roshan_pit.collider_offset),
                _ => None,
            }?;
            match field {
                NumericFieldId::ColOffX => Some(off.0),
                NumericFieldId::ColOffY => Some(off.1),
                _ => Some(off.2),
            }
        }
        NumericFieldId::CanyonWidth
        | NumericFieldId::CanyonBasin
        | NumericFieldId::CanyonMeander
        | NumericFieldId::CanyonWaterY
        | NumericFieldId::RoshanEntAngle
        | NumericFieldId::RoshanEntHalfAngle
        | NumericFieldId::RoshanFloorThick
        | NumericFieldId::RoshanClimbDist => None,
    }
}

fn set_numeric_field_value(
    state: &mut EditorState,
    field: NumericFieldId,
    val: f32,
    ent_q: &mut Query<(&EditorMapEntity, &mut Transform)>,
) -> bool {
    if !val.is_finite() {
        return false;
    }
    match field {
        NumericFieldId::CanyonWidth => {
            state.push_undo();
            state.config.map.canyon.base_half_width = val.clamp(4.0, 40.0);
            state.needs_canyon_rebuild = true;
            let v = state.config.map.canyon.base_half_width;
            state.set_status(format!("Canyon Width = {:.2}", v), false);
            return true;
        }
        NumericFieldId::CanyonBasin => {
            state.push_undo();
            state.config.map.canyon.center_basin_boost = val.clamp(0.0, 60.0);
            state.needs_canyon_rebuild = true;
            let v = state.config.map.canyon.center_basin_boost;
            state.set_status(format!("Canyon Basin = {:.2}", v), false);
            return true;
        }
        NumericFieldId::CanyonMeander => {
            state.push_undo();
            state.config.map.canyon.meander_amplitude = val.clamp(0.0, 50.0);
            state.needs_canyon_rebuild = true;
            let v = state.config.map.canyon.meander_amplitude;
            state.set_status(format!("Canyon Meander = {:.2}", v), false);
            return true;
        }
        NumericFieldId::CanyonWaterY => {
            state.push_undo();
            state.config.map.canyon.water_y = val.clamp(-20.0, 10.0);
            state.needs_canyon_rebuild = true;
            let v = state.config.map.canyon.water_y;
            state.set_status(format!("Canyon Water Y = {:.2}", v), false);
            return true;
        }
        NumericFieldId::RoshanEntAngle => {
            state.push_undo();
            state.config.map.roshan_pit.entrance_angle_deg = val.rem_euclid(360.0);
            let v = state.config.map.roshan_pit.entrance_angle_deg;
            state.set_status(format!("RoshanPit Ent Angle = {:.1}", v), false);
            return true;
        }
        NumericFieldId::RoshanEntHalfAngle => {
            state.push_undo();
            state.config.map.roshan_pit.entrance_half_angle_deg = val.clamp(0.0, 175.0);
            let v = state.config.map.roshan_pit.entrance_half_angle_deg;
            state.set_status(format!("RoshanPit Ent Half = {:.1}", v), false);
            return true;
        }
        NumericFieldId::RoshanFloorThick => {
            state.push_undo();
            state.config.map.roshan_pit.floor_thickness = val.clamp(0.06, 25.0);
            let v = state.config.map.roshan_pit.floor_thickness;
            state.set_status(format!("RoshanPit Floor Thick = {:.2}", v), false);
            return true;
        }
        NumericFieldId::RoshanClimbDist => {
            state.push_undo();
            state.config.map.roshan_pit.climb_enter_distance = val.clamp(0.6, 25.0);
            let v = state.config.map.roshan_pit.climb_enter_distance;
            state.set_status(format!("RoshanPit Climb Dist = {:.2}", v), false);
            return true;
        }
        _ => {}
    }

    let Some(sel) = state.selected else {
        return false;
    };
    state.push_undo();
    let mut applied = false;
    match field {
        NumericFieldId::PosX | NumericFieldId::PosY | NumericFieldId::PosZ => {
            let axis = match field {
                NumericFieldId::PosX => 0,
                NumericFieldId::PosY => 1,
                _ => 2,
            };
            match sel.category {
                EditorCategory::NeutralCamp => {
                    if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                        match axis {
                            0 => c.center.0 = val,
                            1 => c.center.1 = val,
                            _ => c.center.2 = val,
                        }
                        applied = true;
                    }
                }
                EditorCategory::SwingPoint => {
                    if let Some(sp) = state.config.map.swing_points.get_mut(sel.index) {
                        match axis {
                            0 => {
                                let d = val - sp.pulley_pos.0;
                                sp.pulley_pos.0 = val;
                                sp.point_a.0 += d;
                                sp.point_b.0 += d;
                            }
                            1 => sp.pulley_pos.1 = val,
                            _ => {
                                let d = val - sp.pulley_pos.2;
                                sp.pulley_pos.2 = val;
                                sp.point_a.2 += d;
                                sp.point_b.2 += d;
                            }
                        }
                        applied = true;
                    }
                }
                EditorCategory::LaneWaypoint => {
                    if let Some(w) = state
                        .config
                        .map
                        .lanes
                        .get_mut(sel.index)
                        .and_then(|l| l.waypoints.get_mut(sel.sub_index))
                    {
                        match axis {
                            0 => w.0 = val,
                            1 => w.1 = val,
                            _ => w.2 = val,
                        }
                        applied = true;
                    }
                    if applied {
                        state.needs_lanes_rebuild = true;
                    }
                }
                EditorCategory::ElevationZone => {
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let was_depressed = z.elevation < -0.05;
                        let (cx, cz) = elevation_zone_centroid(&z.vertices);
                        match axis {
                            0 => {
                                let d = val - cx;
                                for v in &mut z.vertices { v.0 = ((v.0 + d) * 100.0).round() / 100.0; }
                            }
                            1 => {
                                z.elevation = val.clamp(-20.0, 20.0);
                            }
                            _ => {
                                let d = val - cz;
                                for v in &mut z.vertices { v.1 = ((v.1 + d) * 100.0).round() / 100.0; }
                            }
                        }
                        state.needs_scene_rebuild = true;
                        if was_depressed || z.elevation < -0.05 {
                            state.needs_canyon_rebuild = true;
                        }
                        applied = true;
                    }
                }
                EditorCategory::ElevationVertex => {
                    if let Some(z) = state.config.map.elevation_zones.get_mut(sel.index) {
                        let was_depressed = z.elevation < -0.05;
                        match axis {
                            0 => { if let Some(v) = z.vertices.get_mut(sel.sub_index) { v.0 = val; applied = true; } }
                            1 => { z.elevation = val.clamp(-20.0, 20.0); applied = true; }
                            _ => { if let Some(v) = z.vertices.get_mut(sel.sub_index) { v.1 = val; applied = true; } }
                        }
                        if applied {
                            state.needs_scene_rebuild = true;
                            if was_depressed || z.elevation < -0.05 {
                                state.needs_canyon_rebuild = true;
                            }
                        }
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        match axis {
                            0 => s.position.0 = val,
                            1 => s.position.1 = val,
                            _ => s.position.2 = val,
                        }
                        applied = true;
                    }
                }
                _ => {
                    if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                        match axis {
                            0 => tf.location.0 = val,
                            1 => tf.location.1 = val,
                            _ => tf.location.2 = val,
                        }
                        applied = true;
                    }
                }
            }
            if applied {
                if sel.category == EditorCategory::Tree
                    && sync_tree_biome_for_index(&mut state.config, sel.index)
                {
                    state.needs_scene_rebuild = true;
                } else {
                    sync_entity_transform_live(&state.config, sel, ent_q);
                }
            }
        }
        NumericFieldId::Yaw => {
            if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    s.yaw_deg = val.rem_euclid(360.0);
                    applied = true;
                }
            } else if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                tf.rotation.1 = val.rem_euclid(360.0);
                applied = true;
            }
            if applied {
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        NumericFieldId::Pitch => {
            if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                tf.rotation.0 = val.rem_euclid(360.0);
                applied = true;
            }
            if applied {
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        NumericFieldId::ScaleUniform => {
            if sel.category == EditorCategory::NeutralCamp {
                if let Some(c) = state.config.neutral_camps.camps.get_mut(sel.index) {
                    c.spawn_box_radius = val.clamp(2.0, 20.0);
                    applied = true;
                }
            } else if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    if !s.model_path.trim().is_empty() {
                        let sc = val.max(0.05);
                        s.model_scale = (sc, sc, sc);
                    } else {
                        s.width = val.clamp(1.0, 30.0);
                    }
                    state.needs_scene_rebuild = true;
                    applied = true;
                }
            } else if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                let s = val.max(0.05);
                tf.scale = (s, s, s);
                applied = true;
            }
            if applied {
                if sel.category == EditorCategory::Tree {
                    sync_tree_biome_for_index(&mut state.config, sel.index);
                }
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        NumericFieldId::ScaleY => {
            if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    if !s.model_path.trim().is_empty() {
                        s.model_scale.1 = val.max(0.05);
                    } else {
                        s.height = val.clamp(0.5, 20.0);
                    }
                    state.needs_scene_rebuild = true;
                    applied = true;
                }
            } else if let Some(tf) = get_selection_transform_mut(&mut state.config, sel) {
                tf.scale.1 = val.max(0.05);
                applied = true;
            }
            if applied {
                if sel.category == EditorCategory::Tree {
                    sync_tree_biome_for_index(&mut state.config, sel.index);
                }
                sync_entity_transform_live(&state.config, sel, ent_q);
            }
        }
        NumericFieldId::ColX | NumericFieldId::ColY | NumericFieldId::ColZ => {
            let axis = match field {
                NumericFieldId::ColX => 0,
                NumericFieldId::ColY => 1,
                _ => 2,
            };
            match sel.category {
                EditorCategory::Mountain => {
                    if let Some(m) = state.config.map.mountains.get_mut(sel.index) {
                        let v = val.max(0.05);
                        match axis { 0 => m.size.0 = v, 1 => m.size.1 = v, _ => m.size.2 = v }
                        applied = true;
                    }
                }
                EditorCategory::Obstacle => {
                    if let Some(o) = state.config.obstacles.get_mut(sel.index) {
                        let v = val.max(0.05);
                        match axis { 0 => o.size.0 = v, 1 => o.size.1 = v, _ => o.size.2 = v }
                        applied = true;
                    }
                }
                EditorCategory::Tree => {
                    if let Some(t) = state.config.map.trees.get_mut(sel.index) {
                        match axis {
                            1 => t.trunk_height = val.max(0.2),
                            _ => t.trunk_radius = val.max(0.05),
                        }
                        applied = true;
                    }
                }
                EditorCategory::Barracks => {
                    if let Some(b) = state.config.map.barracks.get_mut(sel.index) {
                        let v = val.max(0.1);
                        match axis { 0 => b.size.0 = v, 1 => b.size.1 = v, _ => b.size.2 = v }
                        applied = true;
                    }
                }
                EditorCategory::Ancient => {
                    if let Some(a) = state.config.map.ancients.get_mut(sel.index) {
                        let v = val.max(0.1);
                        match axis { 0 => a.base_size.0 = v, 1 => a.base_size.1 = v, _ => a.base_size.2 = v }
                        applied = true;
                    }
                }
                EditorCategory::Turret => {
                    if let Some(t) = state.config.map.turrets.get_mut(sel.index) {
                        match axis {
                            1 => t.height = val.max(0.1),
                            _ => t.base_radius = val.max(0.1),
                        }
                        applied = true;
                    }
                }
                EditorCategory::Pond => {
                    if let Some(p) = state.config.map.ponds.get_mut(sel.index) {
                        match axis {
                            0 => p.radius_x = val.clamp(2.0, 80.0),
                            1 => p.depth = val.clamp(0.4, 8.0),
                            _ => p.radius_z = val.clamp(2.0, 80.0),
                        }
                        applied = true;
                    }
                    if applied {
                        sync_entity_transform_live(&state.config, sel, ent_q);
                    }
                }
                EditorCategory::Waterfall => {
                    if let Some(w) = state.config.map.waterfalls.get_mut(sel.index) {
                        match axis {
                            0 => w.size.0 = val.max(1.0),
                            1 => w.size.1 = val.max(1.0),
                            _ => w.size.2 = val.max(0.2),
                        }
                        applied = true;
                    }
                }
                EditorCategory::CustomStair => {
                    if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                        match axis {
                            0 => s.width = val.clamp(1.0, 30.0),
                            1 => s.height = val.clamp(0.5, 20.0),
                            _ => s.length = val.clamp(1.0, 40.0),
                        }
                        state.needs_scene_rebuild = true;
                        applied = true;
                    }
                }
                EditorCategory::RoshanPit => {
                    let rp = &mut state.config.map.roshan_pit;
                    match axis {
                        0 => rp.outer_radius = val.max(rp.inner_radius + 0.5).max(1.0),
                        1 => rp.wall_height = val.max(0.2),
                        _ => rp.inner_radius = val.clamp(0.5, (rp.outer_radius - 0.5).max(0.5)),
                    }
                    if !custom_glb_exists(&rp.model_path) {
                        state.needs_scene_rebuild = true;
                    }
                    applied = true;
                }
                _ => {}
            }
        }
        NumericFieldId::ColOffX | NumericFieldId::ColOffY | NumericFieldId::ColOffZ => {
            if sel.category == EditorCategory::CustomStair {
                if let Some(s) = state.config.map.custom_stairs.get_mut(sel.index) {
                    if !s.model_path.trim().is_empty() {
                        let r = (val * 100.0).round() / 100.0;
                        match field {
                            NumericFieldId::ColOffX => s.model_offset.0 = r,
                            NumericFieldId::ColOffY => s.model_offset.1 = r,
                            _ => s.model_offset.2 = r,
                        }
                        state.needs_scene_rebuild = true;
                        applied = true;
                    } else if field == NumericFieldId::ColOffX {
                        s.step_count = (val.round() as i32).clamp(2, 40) as u32;
                        state.needs_scene_rebuild = true;
                        applied = true;
                    }
                }
            }
            let axis = match field {
                NumericFieldId::ColOffX => 0,
                NumericFieldId::ColOffY => 1,
                _ => 2,
            };
            let off_opt: Option<&mut (f32, f32, f32)> = match sel.category {
                EditorCategory::Mountain => state.config.map.mountains.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Obstacle => state.config.obstacles.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Tree => state.config.map.trees.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Turret => state.config.map.turrets.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Barracks => state.config.map.barracks.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::Ancient => state.config.map.ancients.get_mut(sel.index).map(|x| &mut x.collider_offset),
                EditorCategory::RoshanPit => Some(&mut state.config.map.roshan_pit.collider_offset),
                _ => None,
            };
            if let Some(off) = off_opt {
                let r = (val * 100.0).round() / 100.0;
                match axis { 0 => off.0 = r, 1 => off.1 = r, _ => off.2 = r }
                applied = true;
            }
        }
        _ => {}
    }

    if applied {
        state.set_status(format!("{:?} = {:.2}", field, val), false);
    }
    applied
}

fn editor_numeric_input_system(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut key_events: MessageReader<KeyboardInput>,
    field_q: Query<(&Hovered, &EditorNumericField), With<UiButton>>,
    mut state: ResMut<EditorState>,
    mut ent_q: Query<(&EditorMapEntity, &mut Transform)>,
) {
    state.input_consumed_keys_this_frame = false;

    // 1. Handle left click on numeric field boxes (or clicking outside to commit)
    if mouse_buttons.just_pressed(MouseButton::Left) {
        let mut clicked_field: Option<NumericFieldId> = None;
        for (hovered, nf) in field_q.iter() {
            if hovered.get() {
                clicked_field = Some(nf.0);
                break;
            }
        }

        if let Some(fid) = clicked_field {
            // If clicking a different field while one is open, commit previous first
            if let Some((prev_fid, prev_buf, _)) = state.active_input.take() {
                if prev_fid != fid {
                    if let Ok(v) = prev_buf.trim().parse::<f32>() {
                        set_numeric_field_value(&mut state, prev_fid, v, &mut ent_q);
                    }
                } else {
                    // Clicking same field keeps it open
                    state.active_input = Some((prev_fid, prev_buf, false));
                    key_events.clear();
                    return;
                }
            }
            if let Some(cur_val) = get_numeric_field_value(&state.config, state.selected, fid) {
                let init_str = f_ron(cur_val);
                state.active_input = Some((fid, init_str, true));
                state.set_status(
                    format!("Editing {:?}: type number and press Enter (Esc to cancel)", fid),
                    false,
                );
            }
            key_events.clear();
            return;
        } else if let Some((prev_fid, prev_buf, _)) = state.active_input.take() {
            // Clicked outside numeric box -> commit if valid
            if let Ok(v) = prev_buf.trim().parse::<f32>() {
                set_numeric_field_value(&mut state, prev_fid, v, &mut ent_q);
            }
            state.input_consumed_keys_this_frame = true;
        }
    }

    // 2. If no numeric field is focused, drain key events and return
    let Some((fid, mut buf, mut replace_first)) = state.active_input.clone() else {
        key_events.clear();
        return;
    };

    let mut commit = false;
    let mut cancel = false;

    for ev in key_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        state.input_consumed_keys_this_frame = true;
        if ev.key_code == KeyCode::NumpadEnter {
            commit = true;
            break;
        }
        match ev.logical_key {
            Key::Escape => {
                cancel = true;
                break;
            }
            Key::Enter => {
                commit = true;
                break;
            }
            Key::Backspace => {
                replace_first = false;
                buf.pop();
            }
            Key::Character(ref s) => {
                for raw_ch in s.chars() {
                    // Support both ASCII digits and Persian/Arabic digits
                    let ch = match raw_ch {
                        '۰' | '٠' => '0',
                        '۱' | '١' => '1',
                        '۲' | '٢' => '2',
                        '۳' | '٣' => '3',
                        '۴' | '٤' => '4',
                        '۵' | '٥' => '5',
                        '۶' | '٦' => '6',
                        '۷' | '٧' => '7',
                        '۸' | '٨' => '8',
                        '۹' | '٩' => '9',
                        '٫' | '/' => '.',
                        other => other,
                    };
                    if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == '+' {
                        if replace_first {
                            buf.clear();
                            replace_first = false;
                        }
                        if ch == '.' && buf.contains('.') {
                            continue;
                        }
                        if (ch == '-' || ch == '+') && !buf.is_empty() {
                            continue;
                        }
                        if buf.len() < 12 {
                            buf.push(ch);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if cancel {
        state.active_input = None;
        state.input_consumed_keys_this_frame = true;
        state.set_status("Numeric edit cancelled.", false);
    } else if commit {
        state.active_input = None;
        state.input_consumed_keys_this_frame = true;
        if let Ok(v) = buf.trim().parse::<f32>() {
            set_numeric_field_value(&mut state, fid, v, &mut ent_q);
        } else {
            state.set_status(format!("Invalid number: '{}'", buf), true);
        }
    } else {
        state.active_input = Some((fid, buf, replace_first));
    }
}

fn editor_update_numeric_fields_ui(
    state: Res<EditorState>,
    mut text_q: Query<(&EditorNumericFieldText, &mut Text, &mut TextColor)>,
    mut box_q: Query<(&EditorNumericField, &Hovered, &mut BackgroundColor, &mut BorderColor)>,
) {
    for (nf, mut txt, mut col) in text_q.iter_mut() {
        if let Some((active_fid, ref buf, replace_first)) = state.active_input {
            if active_fid == nf.0 {
                txt.0 = format!("{}|", buf);
                col.0 = if replace_first {
                    Color::srgb(0.45, 0.95, 1.0)
                } else {
                    Color::srgb(1.0, 0.92, 0.42)
                };
                continue;
            }
        }
        if let Some(val) = get_numeric_field_value(&state.config, state.selected, nf.0) {
            txt.0 = format!("{:.2}", val);
            col.0 = Color::srgb(0.92, 0.96, 1.0);
        } else {
            txt.0 = "--".to_string();
            col.0 = Color::srgb(0.42, 0.48, 0.56);
        }
    }

    for (nf, hovered, mut bg, mut border) in box_q.iter_mut() {
        let is_focused = state
            .active_input
            .as_ref()
            .is_some_and(|(active_fid, _, _)| *active_fid == nf.0);
        let has_val = get_numeric_field_value(&state.config, state.selected, nf.0).is_some();
        if is_focused {
            bg.0 = Color::srgba(0.10, 0.18, 0.28, 0.99);
            *border = BorderColor::all(Color::srgba(0.98, 0.85, 0.30, 0.98));
        } else if hovered.get() && has_val {
            bg.0 = Color::srgba(0.10, 0.15, 0.24, 0.98);
            *border = BorderColor::all(Color::srgba(0.45, 0.78, 0.98, 0.92));
        } else {
            bg.0 = Color::srgba(0.05, 0.08, 0.13, 0.96);
            *border = BorderColor::all(Color::srgba(0.30, 0.44, 0.62, 0.72));
        }
    }
}

fn editor_animate_water(
    time: Res<Time>,
    cam_q: Query<&GlobalTransform, With<EditorCamera>>,
    mut water_mats: ResMut<Assets<WaterSurfaceMaterial>>,
    mut pond_mats: ResMut<Assets<PondWaterMaterial>>,
) {
    let t = time.elapsed_secs();
    let cam_pos = cam_q.single().map(|g| g.translation()).unwrap_or(Vec3::new(0.0, 80.0, 60.0));
    for (_, mat) in water_mats.iter_mut() {
        mat.uniforms.flow_and_params.z = t;
        mat.uniforms.camera_pos = Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 0.22);
    }
    for (_, pmat) in pond_mats.iter_mut() {
        pmat.uniforms.params.x = t;
    }
}

// -----------------------------------------------------------------------------
// Surgical Non-Destructive `config.ron` Saver (Preserves All Other Sections!)
// -----------------------------------------------------------------------------

fn f_ron(v: f32) -> String {
    let r = (v * 100.0).round() / 100.0;
    let s = format!("{:.2}", r);
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{}0", trimmed)
    } else {
        trimmed.to_string()
    }
}

fn t3_ron(v: (f32, f32, f32)) -> String {
    format!("({}, {}, {})", f_ron(v.0), f_ron(v.1), f_ron(v.2))
}

fn t2_ron(v: (f32, f32)) -> String {
    format!("({}, {})", f_ron(v.0), f_ron(v.1))
}

fn mtf_ron(m: &ModelTransformConfig) -> String {
    format!(
        "ModelTransformConfig(location: {}, rotation: {}, scale: {})",
        t3_ron(m.location),
        t3_ron(m.rotation),
        t3_ron(m.scale)
    )
}

fn replace_ron_field_block(src: &str, field_prefix: &str, open_ch: char, close_ch: char, replacement_inner: &str) -> Result<String, String> {
    let Some(start_idx) = src.find(field_prefix) else {
        return Err(format!("Field '{}' not found in config.ron", field_prefix));
    };
    let open_pos = start_idx + field_prefix.len() - 1;
    let bytes = src.as_bytes();
    if bytes[open_pos] as char != open_ch {
        return Err(format!("Expected '{}' at end of '{}'", open_ch, field_prefix));
    }

    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    let mut in_line_comment = false;
    let mut end_pos = None;
    let mut i = open_pos;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_str {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] as char == '/' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if ch == '"' {
            in_str = true;
            i += 1;
            continue;
        }
        if ch == open_ch {
            depth += 1;
        } else if ch == close_ch {
            depth -= 1;
            if depth == 0 {
                end_pos = Some(i);
                break;
            }
        }
        i += 1;
    }

    let Some(close_pos) = end_pos else {
        return Err(format!("Unclosed block for '{}'", field_prefix));
    };

    let mut out = String::with_capacity(src.len() + replacement_inner.len());
    out.push_str(&src[..=open_pos]);
    out.push_str(replacement_inner);
    out.push_str(&src[close_pos..]);
    Ok(out)
}

fn save_map_sections_to_config_ron(cfg: &GameConfig, path: &Path) -> Result<PathBuf, String> {
    let original = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading {}: {}", path.display(), e))?;

    let mut text = original.clone();

    // 1. neutral_camps.camps
    let mut camps_s = String::from("\n");
    for c in &cfg.neutral_camps.camps {
        let creeps = c.creep_type_ids.iter().map(|s| format!("\"{}\"", s)).collect::<Vec<_>>().join(", ");
        camps_s.push_str(&format!(
            "            NeutralCampDef(id: \"{}\", team_side: {:?}, center: {}, spawn_box_radius: {}, creep_type_ids: [{}]),\n",
            c.id, c.team_side, t3_ron(c.center), f_ron(c.spawn_box_radius), creeps
        ));
    }
    camps_s.push_str("        ");
    text = replace_ron_field_block(&text, "        camps: [", '[', ']', &camps_s)?;

    // 2. canyon
    let c = &cfg.map.canyon;
    let canyon_s = format!(
        "\n            enabled: {},\n            start_corner: {},\n            end_corner: {},\n            water_y: {},\n            floor_depth: {},\n            base_half_width: {},\n            center_basin_boost: {},\n            meander_amplitude: {},\n            flow_dir: {},\n            water_color_rgb: {},\n            foam_color_rgb: {},\n            mist_color_rgb: {},\n            mist_height_offset: {},\n            mist_fade_distance: {},\n            mist_intensity: {},\n            mist_drift_speed: {},\n            grid_resolution: ({}, {}),\n            occlusion_fade_enabled: {},\n        ",
        c.enabled, t2_ron(c.start_corner), t2_ron(c.end_corner),
        f_ron(c.water_y), f_ron(c.floor_depth), f_ron(c.base_half_width),
        f_ron(c.center_basin_boost), f_ron(c.meander_amplitude), t2_ron(c.flow_dir),
        t3_ron(c.water_color_rgb), t3_ron(c.foam_color_rgb), t3_ron(c.mist_color_rgb),
        f_ron(c.mist_height_offset), f_ron(c.mist_fade_distance), f_ron(c.mist_intensity),
        f_ron(c.mist_drift_speed), c.grid_resolution.0, c.grid_resolution.1, c.occlusion_fade_enabled
    );
    text = replace_ron_field_block(&text, "        canyon: CanyonConfig(", '(', ')', &canyon_s)?;

    // 3. terrains
    let mut terr_s = String::from("\n");
    for p in &cfg.map.terrains {
        terr_s.push_str(&format!(
            "            TerrainPlatformDef(id: \"{}\", model_path: \"{}\", model_transform: {}, team: {:?}, elevation_tier: {}, size: {}, color_rgb: {}, roughness: {}),\n",
            p.id, p.model_path, mtf_ron(&p.model_transform), p.team, p.elevation_tier, t3_ron(p.size), t3_ron(p.color_rgb), f_ron(p.roughness)
        ));
    }
    terr_s.push_str("        ");
    text = replace_ron_field_block(&text, "        terrains: [", '[', ']', &terr_s)?;

    // 4. waterfalls
    let mut wf_s = String::from("\n");
    for w in &cfg.map.waterfalls {
        wf_s.push_str(&format!(
            "            WaterfallDef(id: \"{}\", model_path: \"{}\", model_transform: {}, size: {}, water_color_rgb: {}, foam_emissive_rgb: {}, mist_particle_interval_secs: {}, occlusion_fade_enabled: {}),\n",
            w.id, w.model_path, mtf_ron(&w.model_transform), t3_ron(w.size), t3_ron(w.water_color_rgb), t3_ron(w.foam_emissive_rgb), f_ron(w.mist_particle_interval_secs), w.occlusion_fade_enabled
        ));
    }
    wf_s.push_str("        ");
    text = replace_ron_field_block(&text, "        waterfalls: [", '[', ']', &wf_s)?;

    // 4b. ponds
    let mut pond_s = String::from("\n");
    for p in &cfg.map.ponds {
        pond_s.push_str(&format!(
            "            PondDef(id: \"{}\", model_transform: {}, radius_x: {}, radius_z: {}, depth: {}, deep_color_rgb: {}, shallow_color_rgb: {}, rim_color_rgb: {}, lily_density: {}, koi_count: {}, ripple_speed: {}, occlusion_fade_enabled: {}),\n",
            p.id, mtf_ron(&p.model_transform), f_ron(p.radius_x), f_ron(p.radius_z), f_ron(p.depth),
            t3_ron(p.deep_color_rgb), t3_ron(p.shallow_color_rgb), t3_ron(p.rim_color_rgb),
            f_ron(p.lily_density), p.koi_count, f_ron(p.ripple_speed), p.occlusion_fade_enabled
        ));
    }
    pond_s.push_str("        ");
    text = replace_ron_field_block(&text, "        ponds: [", '[', ']', &pond_s)?;

    // 4c. roshan_pit
    let rp = &cfg.map.roshan_pit;
    let fl = &rp.fire_lights;
    let brazier_angles = fl
        .brazier_angles_deg
        .iter()
        .map(|a| f_ron(*a))
        .collect::<Vec<_>>()
        .join(", ");
    let roshan_s = format!(
        "\n            occlusion_fade_enabled: {},\n            enabled: {},\n            id: \"{}\",\n            model_path: \"{}\",\n            model_transform: {},\n            collider_offset: {},\n            outer_radius: {},\n            inner_radius: {},\n            wall_height: {},\n            floor_thickness: {},\n            entrance_angle_deg: {},\n            entrance_half_angle_deg: {},\n            climb_enter_anim: \"{}\",\n            climb_enter_distance: {},\n            color_rgb: {},\n            roughness: {},\n            fire_lights: RoshanPitFireLightsConfig(\n                enabled: {},\n                brazier_angles_deg: [{}],\n                brazier_radius_ratio: {},\n                brazier_height: {},\n                brazier_scale: {},\n                light_color_rgb: {},\n                light_intensity: {},\n                light_range: {},\n                center_fill_intensity: {},\n                center_fill_height: {},\n                center_fill_range: {},\n                flicker_amplitude_ratio: {},\n                flicker_speed: {},\n                flame_core_color_rgb: {},\n                flame_emissive_rgb: {},\n                brazier_bowl_color_rgb: {},\n            ),\n        ",
        rp.occlusion_fade_enabled,
        rp.enabled,
        rp.id,
        rp.model_path,
        mtf_ron(&rp.model_transform),
        t3_ron(rp.collider_offset),
        f_ron(rp.outer_radius),
        f_ron(rp.inner_radius),
        f_ron(rp.wall_height),
        f_ron(rp.floor_thickness),
        f_ron(rp.entrance_angle_deg),
        f_ron(rp.entrance_half_angle_deg),
        rp.climb_enter_anim,
        f_ron(rp.climb_enter_distance),
        t3_ron(rp.color_rgb),
        f_ron(rp.roughness),
        fl.enabled,
        brazier_angles,
        f_ron(fl.brazier_radius_ratio),
        f_ron(fl.brazier_height),
        f_ron(fl.brazier_scale),
        t3_ron(fl.light_color_rgb),
        f_ron(fl.light_intensity),
        f_ron(fl.light_range),
        f_ron(fl.center_fill_intensity),
        f_ron(fl.center_fill_height),
        f_ron(fl.center_fill_range),
        f_ron(fl.flicker_amplitude_ratio),
        f_ron(fl.flicker_speed),
        t3_ron(fl.flame_core_color_rgb),
        t3_ron(fl.flame_emissive_rgb),
        t3_ron(fl.brazier_bowl_color_rgb),
    );
    text = replace_ron_field_block(&text, "        roshan_pit: RoshanPitConfig(", '(', ')', &roshan_s)?;

    // 5. fountains
    let mut ft_s = String::from("\n");
    for f in &cfg.map.fountains {
        ft_s.push_str(&format!(
            "            FountainDef(id: \"{}\", model_path: \"{}\", model_transform: {}, team: {:?}, outer_radius: {}, inner_radius: {}, rim_height: {}, heal_radius: {}, heal_per_sec: {}, enemy_damage_per_sec: {}, fire_rate_secs: {}, projectile_speed: {}, true_sight_radius: {}, stone_color_rgb: {}, water_emissive_rgb: {}),\n",
            f.id, f.model_path, mtf_ron(&f.model_transform), f.team, f_ron(f.outer_radius), f_ron(f.inner_radius), f_ron(f.rim_height), f_ron(f.heal_radius), f_ron(f.heal_per_sec), f_ron(f.enemy_damage_per_sec), f_ron(f.fire_rate_secs), f_ron(f.projectile_speed), f_ron(f.true_sight_radius), t3_ron(f.stone_color_rgb), t3_ron(f.water_emissive_rgb)
        ));
    }
    ft_s.push_str("        ");
    text = replace_ron_field_block(&text, "        fountains: [", '[', ']', &ft_s)?;

    // 6. ancients
    let mut anc_s = String::from("\n");
    for a in &cfg.map.ancients {
        anc_s.push_str(&format!(
            "            AncientDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, team: {:?}, base_size: {}, core_radius: {}, core_height: {}, hp_bar_height_offset: {}, max_hp: {}, armor: {}, backdoor_protection_requires_creeps: {}, color_rgb: {}, core_emissive_rgb: {}),\n",
            a.occlusion_fade_enabled, a.id, a.model_path, mtf_ron(&a.model_transform), t3_ron(a.collider_offset), a.team, t3_ron(a.base_size), f_ron(a.core_radius), f_ron(a.core_height), f_ron(a.hp_bar_height_offset), f_ron(a.max_hp), f_ron(a.armor), a.backdoor_protection_requires_creeps, t3_ron(a.color_rgb), t3_ron(a.core_emissive_rgb)
        ));
    }
    anc_s.push_str("        ");
    text = replace_ron_field_block(&text, "        ancients: [", '[', ']', &anc_s)?;

    // 7. turrets
    let mut tur_s = String::from("\n");
    for t in &cfg.map.turrets {
        tur_s.push_str(&format!(
            "            TurretDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, team: {:?}, lane: {:?}, tier: {}, base_radius: {}, height: {}, head_radius: {}, max_hp: {}, armor: {}, bullet_damage: {}, fire_rate_secs: {}, projectile_speed: {}, bullet_max_range: {}, vision_range: {}, attack_range: {}, gold_bounty: {}, xp_bounty: {}, backdoor_protection_requires_creeps: {}, color_rgb: {}, crystal_emissive_rgb: {}),\n",
            t.occlusion_fade_enabled, t.id, t.model_path, mtf_ron(&t.model_transform), t3_ron(t.collider_offset), t.team, t.lane, t.tier, f_ron(t.base_radius), f_ron(t.height), f_ron(t.head_radius), f_ron(t.max_hp), f_ron(t.armor), f_ron(t.bullet_damage), f_ron(t.fire_rate_secs), f_ron(t.projectile_speed), f_ron(t.bullet_max_range), f_ron(t.vision_range), f_ron(t.attack_range), t.gold_bounty, t.xp_bounty, t.backdoor_protection_requires_creeps, t3_ron(t.color_rgb), t3_ron(t.crystal_emissive_rgb)
        ));
    }
    tur_s.push_str("        ");
    text = replace_ron_field_block(&text, "        turrets: [", '[', ']', &tur_s)?;

    // 8. barracks
    let mut bar_s = String::from("\n");
    for b in &cfg.map.barracks {
        bar_s.push_str(&format!(
            "            BarracksDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, team: {:?}, lane: {:?}, kind: {:?}, size: {}, max_hp: {}, armor: {}, gold_bounty: {}, xp_bounty: {}, backdoor_protection_requires_creeps: {}, color_rgb: {}, accent_emissive_rgb: {}),\n",
            b.occlusion_fade_enabled, b.id, b.model_path, mtf_ron(&b.model_transform), t3_ron(b.collider_offset), b.team, b.lane, b.kind, t3_ron(b.size), f_ron(b.max_hp), f_ron(b.armor), b.gold_bounty, b.xp_bounty, b.backdoor_protection_requires_creeps, t3_ron(b.color_rgb), t3_ron(b.accent_emissive_rgb)
        ));
    }
    bar_s.push_str("        ");
    text = replace_ron_field_block(&text, "        barracks: [", '[', ']', &bar_s)?;

    // 9. mountains
    let mut mtn_s = String::from("\n");
    for m in &cfg.map.mountains {
        mtn_s.push_str(&format!(
            "            MountainDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, size: {}, color_rgb: {}, roughness: {}, climbable: {}),\n",
            m.occlusion_fade_enabled, m.id, m.model_path, mtf_ron(&m.model_transform), t3_ron(m.collider_offset), t3_ron(m.size), t3_ron(m.color_rgb), f_ron(m.roughness), m.climbable
        ));
    }
    mtn_s.push_str("        ");
    text = replace_ron_field_block(&text, "        mountains: [", '[', ']', &mtn_s)?;

    // 10. trees
    let mut tree_s = String::from("\n");
    for t in &cfg.map.trees {
        tree_s.push_str(&format!(
            "            TreeDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, tree_size: {:?}, trunk_radius: {}, trunk_height: {}, canopy_radius: {}, canopy_height: {}, trunk_color_rgb: {}, canopy_color_rgb: {}),\n",
            t.occlusion_fade_enabled, t.id, t.model_path, mtf_ron(&t.model_transform), t3_ron(t.collider_offset), t.tree_size, f_ron(t.trunk_radius), f_ron(t.trunk_height), f_ron(t.canopy_radius), f_ron(t.canopy_height), t3_ron(t.trunk_color_rgb), t3_ron(t.canopy_color_rgb)
        ));
    }
    tree_s.push_str("        ");
    text = replace_ron_field_block(&text, "        trees: [", '[', ']', &tree_s)?;

    // 11. lanes
    let mut lane_s = String::from("\n");
    for l in &cfg.map.lanes {
        let mut wps = String::from("\n");
        for w in &l.waypoints {
            wps.push_str(&format!("                    {},\n", t3_ron(*w)));
        }
        wps.push_str("                ");
        lane_s.push_str(&format!(
            "            LanePathDef(\n                occlusion_fade_enabled: {},\n                id: \"{}\",\n                lane: {:?},\n                width: {},\n                thickness: {},\n                color_rgb: {},\n                roughness: {},\n                waypoints: [{}],\n                dawn_entrance_stair: LaneEntranceStairDef(\n                    model_path: \"{}\",\n                    model_transform: {},\n                    occlusion_fade_enabled: {},\n                ),\n                dusk_entrance_stair: LaneEntranceStairDef(\n                    model_path: \"{}\",\n                    model_transform: {},\n                    occlusion_fade_enabled: {},\n                ),\n            ),\n",
            l.occlusion_fade_enabled, l.id, l.lane, f_ron(l.width), f_ron(l.thickness),
            t3_ron(l.color_rgb), f_ron(l.roughness), wps,
            l.dawn_entrance_stair.model_path, mtf_ron(&l.dawn_entrance_stair.model_transform), l.dawn_entrance_stair.occlusion_fade_enabled,
            l.dusk_entrance_stair.model_path, mtf_ron(&l.dusk_entrance_stair.model_transform), l.dusk_entrance_stair.occlusion_fade_enabled
        ));
    }
    lane_s.push_str("        ");
    text = replace_ron_field_block(&text, "        lanes: [", '[', ']', &lane_s)?;

    // 11b. elevation_zones (upsert: replace if present, else insert right after lanes: [...])
    let mut ez_s = String::from("\n");
    for z in &cfg.map.elevation_zones {
        let verts_s = z.vertices.iter().map(|v| t2_ron(*v)).collect::<Vec<_>>().join(", ");
        ez_s.push_str(&format!(
            "            ElevationZoneDef(id: \"{}\", elevation: {}, vertices: [{}], top_color_rgb: {}, wall_color_rgb: {}, roughness: {}),\n",
            z.id, f_ron(z.elevation), verts_s, t3_ron(z.top_color_rgb), t3_ron(z.wall_color_rgb), f_ron(z.roughness)
        ));
    }
    ez_s.push_str("        ");
    if text.contains("        elevation_zones: [") {
        text = replace_ron_field_block(&text, "        elevation_zones: [", '[', ']', &ez_s)?;
    } else if !cfg.map.elevation_zones.is_empty() {
        let insert_block = format!("\n        elevation_zones: [{}],", ez_s);
        let anchor = "        lanes: [";
        if let Some(start_idx) = text.find(anchor) {
            let open_pos = start_idx + anchor.len() - 1;
            let bytes = text.as_bytes();
            let mut depth = 0i32;
            let mut in_str = false;
            let mut esc = false;
            let mut close_pos = None;
            for (i, &b) in bytes.iter().enumerate().skip(open_pos) {
                let c = b as char;
                if in_str {
                    if esc { esc = false; } else if c == '\\' { esc = true; } else if c == '"' { in_str = false; }
                    continue;
                }
                if c == '"' { in_str = true; continue; }
                if c == '[' { depth += 1; } else if c == ']' {
                    depth -= 1;
                    if depth == 0 { close_pos = Some(i); break; }
                }
            }
            if let Some(cp) = close_pos {
                let mut pos = cp + 1;
                if bytes.get(pos).copied() == Some(b',') { pos += 1; }
                let mut out = String::with_capacity(text.len() + insert_block.len());
                out.push_str(&text[..pos]);
                out.push_str(&insert_block);
                out.push_str(&text[pos..]);
                text = out;
            }
        }
    }

    // 11c. custom_stairs (upsert: replace if present, else insert right after elevation_zones or lanes)
    let mut cs_s = String::from("\n");
    for s in &cfg.map.custom_stairs {
        cs_s.push_str(&format!(
            "            CustomStairDef(id: \"{}\", position: {}, yaw_deg: {}, width: {}, length: {}, height: {}, step_count: {}, model_path: \"{}\", model_scale: {}, model_offset: {}, model_yaw_offset_deg: {}, color_rgb: {}, roughness: {}),\n",
            s.id, t3_ron(s.position), f_ron(s.yaw_deg), f_ron(s.width), f_ron(s.length), f_ron(s.height), s.step_count, s.model_path, t3_ron(s.model_scale), t3_ron(s.model_offset), f_ron(s.model_yaw_offset_deg), t3_ron(s.color_rgb), f_ron(s.roughness)
        ));
    }
    cs_s.push_str("        ");
    if text.contains("        custom_stairs: [") {
        text = replace_ron_field_block(&text, "        custom_stairs: [", '[', ']', &cs_s)?;
    } else if !cfg.map.custom_stairs.is_empty() {
        let insert_block = format!("\n        custom_stairs: [{}],", cs_s);
        let anchor = if text.contains("        elevation_zones: [") {
            "        elevation_zones: ["
        } else {
            "        lanes: ["
        };
        if let Some(start_idx) = text.find(anchor) {
            let open_pos = start_idx + anchor.len() - 1;
            let bytes = text.as_bytes();
            let mut depth = 0i32;
            let mut in_str = false;
            let mut esc = false;
            let mut close_pos = None;
            for (i, &b) in bytes.iter().enumerate().skip(open_pos) {
                let c = b as char;
                if in_str {
                    if esc { esc = false; } else if c == '\\' { esc = true; } else if c == '"' { in_str = false; }
                    continue;
                }
                if c == '"' { in_str = true; continue; }
                if c == '[' { depth += 1; } else if c == ']' {
                    depth -= 1;
                    if depth == 0 { close_pos = Some(i); break; }
                }
            }
            if let Some(cp) = close_pos {
                let mut pos = cp + 1;
                if bytes.get(pos).copied() == Some(b',') { pos += 1; }
                let mut out = String::with_capacity(text.len() + insert_block.len());
                out.push_str(&text[..pos]);
                out.push_str(&insert_block);
                out.push_str(&text[pos..]);
                text = out;
            }
        }
    }

    // 12. obstacles
    let mut obs_s = String::from("\n");
    for o in &cfg.obstacles {
        let vs = o.vault_sides.iter().map(|v| format!("{:?}", v)).collect::<Vec<_>>().join(", ");
        obs_s.push_str(&format!(
            "        ObstacleDef(occlusion_fade_enabled: {}, id: \"{}\", model_path: \"{}\", model_transform: {}, collider_offset: {}, kind: {:?}, size: {}, can_vault: {}, vault_sides: [{}], vault_height_offset: {}, color_rgb: {}, roughness: {}),\n",
            o.occlusion_fade_enabled, o.id, o.model_path, mtf_ron(&o.model_transform), t3_ron(o.collider_offset), o.kind, t3_ron(o.size), o.can_vault, vs, f_ron(o.vault_height_offset), t3_ron(o.color_rgb), f_ron(o.roughness)
        ));
    }
    obs_s.push_str("    ");
    text = replace_ron_field_block(&text, "    obstacles: [", '[', ']', &obs_s)?;

    // Validate before touching disk so config.ron can NEVER be corrupted!
    let check = std::panic::catch_unwind(|| {
        let _ = GameConfig::load_from_str(&text, "editor_save_validation");
    });
    if check.is_err() {
        return Err("Validation failed (e.g. duplicate ID or biome mismatch); disk file untouched!".to_string());
    }

    // Automatic backup before overwrite
    let backup_path = path.with_extension("ron.bak");
    std::fs::write(&backup_path, &original)
        .map_err(|e| format!("Failed writing backup {}: {}", backup_path.display(), e))?;

    std::fs::write(path, &text)
        .map_err(|e| format!("Failed writing {}: {}", path.display(), e))?;

    Ok(backup_path)
}