#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bevy::animation::AnimatedBy;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::input::ButtonState;
use bevy::asset::RenderAssetUsages;
use bevy::gltf::GltfMaterialName;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::camera::{ClearColorConfig, Hdr, RenderTarget};
use bevy::math::Affine2;
use bevy::post_process::bloom::Bloom;
use bevy_hanabi::prelude::HanabiMainCamera;
use bevy::render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages};
use bevy::shader::ShaderRef;
use bevy::gltf::Gltf;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, GlobalAmbientLight, NotShadowCaster};
use bevy::diagnostic::{DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::settings::{PowerPreference, RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::Button as UiButton;
use bevy::transform::TransformSystems;
use bevy::window::{CursorOptions, MonitorSelection, PresentMode, PrimaryWindow, WindowMode, WindowResolution};
use moba_shared::{
    WeatherKind,
    ancient_physics_bundle, barracks_physics_bundle, center_bridge_physics_bundle, is_point_in_roshan_pit_circle, roshan_pit_physics_bundles, create_shared_renet_client,
    entrance_stair_physics_bundle, grenade_physics_bundle, ground_physics_bundle, lane_segment_physics_bundle,
    mountain_physics_bundle, obstacle_physics_bundle, orient_soldier_towards,
    particle_physics_bundle, ramp_physics_bundle, reconcile_soldier_physics_pos,
    shell_casing_physics_bundle, target_physics_bundle,
    terrain_platform_physics_bundle, tree_physics_bundle, turret_physics_bundle,
    apply_client_cli_overrides, ClientInputCommand, ClientLobbyMessage, CourierOrder, CourierSnapshot, CreepAnimState, CreepSnapshot,
    ClientPhysicsPredictionState, HeroSnapshot, MatchPhase, MatchStateSnapshot,
    resolve_teleport_destination_from_snapshots, ActiveTeleportSnapshot, ActiveWeaponSlot,
    AncientSnapshot, BarracksSnapshot, ChatMessageEntry, ChatMessageKind,
    CustomPhysicsWorld, PausePhase, PauseSnapshot, soldier_collision_groups, ModelTransformConfig,
    RemotePlayerSnapshot, ServerLobbyPacket, TopBarHeroInfo, TurretSnapshot, SharedFogOfWar,
    GrenadeKind, GrenadeZoneKind, GrenadeZoneSnapshot, WeaponKind, CHANNEL_RELIABLE_LOBBY,
    BulletVfxSource, FOW_GRID_H, FOW_GRID_W, ColliderDisabled, GameConfig,
    GameplayFxEvent, HeroKillRewardEntry, ItemsConfig, MapObjectId, MobaSharedPhysicsPlugin, PhysicsRole, PhysicsSoldier,
    ScoreboardHeroInfo, ServerWorldSnapshot, SpectatorCameraMode, SpectatorFogMode, SpectatorPlaybackSnapshot, Stance, TeamId, UpperBodyAction, Velocity, CHANNEL_RELIABLE_FX,
    CHANNEL_UNRELIABLE_STATE,
};
use renet::RenetClient;
use renet_netcode::NetcodeClientTransport;
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::path::Path;
use std::time::Duration;

mod audio_client;
mod backend_client;
mod bot_match_client;
mod demo_client;
mod pregame_ui;
mod updater_client;
mod vfx_client;
use backend_client::BackendClient;
use pregame_ui::{AppScreenState, PendingMatchConnection, PreGamePlugin, PreGameSessionState};
use vfx_client::{build_canyon_terrain_and_river_meshes, build_curved_waterfall_mesh, BulletVfxRegistry, ClientVfxEvent, FlameBeamMaterial, FlameBeamUniforms, MobaVfxPlugin, TeleportPortalMaterial, TeleportPortalUniforms, FireZoneMaterial, FireZoneUniforms, SmokeCloudMaterial, SmokeCloudUniforms, ToxicPoolMaterial, ToxicPoolUniforms, VisionZoneMaterial, VisionZoneUniforms, VortexZoneMaterial, VortexZoneUniforms, TectonicWallMaterial, TectonicWallUniforms, BioNanoZoneMaterial, BioNanoZoneUniforms, VfxEventQueue, WaterSurfaceMaterial, WaterUniforms, WeatherVfxState};
mod shop_client;
use audio_client::{ActiveBeamAudio, AudioEventQueue, AudioFrameContext, ClientAudioEvent, MobaAudioPlugin};
use shop_client::{spawn_item_icon_badge, CourierControlState, InventoryDragDropBridge, ItemIconCache, SettingsUiState, UserCameraCursorSettings, ShopContextSnapshot, ShopOutgoingQueue, ShopPlugin, ShopUiState, TeleportPreviewState, VerticalAimKeyState, WorldDropTarget};


#[cfg(not(debug_assertions))]
fn load_client_config() -> (GameConfig, bool) {
    if Path::new("config.ron").is_file() {
        (GameConfig::load_from_file("config.ron"), true)
    } else if Path::new("../../config.ron").is_file() {
        (GameConfig::load_from_file("../../config.ron"), true)
    } else {
        (
            GameConfig::load_from_str(include_str!("../../config.ron"), "embedded:config.ron"),
            false,
        )
    }
}

#[cfg(debug_assertions)]
fn load_client_config() -> (GameConfig, bool) {
    if Path::new("config.ron").is_file() {
        (GameConfig::load_from_file("config.ron"), true)
    } else if Path::new("../../config.ron").is_file() {
        (GameConfig::load_from_file("../../config.ron"), true)
    } else {
        panic!("خطای بحرانی: فایل config.ron در مسیر لوکال پیدا نشد!");
    }
}

#[cfg(not(debug_assertions))]
fn load_client_items_config() -> (ItemsConfig, bool) {
    if Path::new("items.ron").is_file() {
        (ItemsConfig::load_from_file("items.ron"), true)
    } else if Path::new("../../items.ron").is_file() {
        (ItemsConfig::load_from_file("../../items.ron"), true)
    } else {
        (
            ItemsConfig::load_from_str(include_str!("../../items.ron"), "embedded:items.ron"),
            false,
        )
    }
}

#[cfg(debug_assertions)]
fn load_client_items_config() -> (ItemsConfig, bool) {
    if Path::new("items.ron").is_file() {
        (ItemsConfig::load_from_file("items.ron"), true)
    } else if Path::new("../../items.ron").is_file() {
        (ItemsConfig::load_from_file("../../items.ron"), true)
    } else {
        panic!("خطای بحرانی: فایل items.ron در مسیر لوکال پیدا نشد!");
    }
}

fn present_mode_from_config(mode: moba_shared::PresentModeSetting) -> PresentMode {
    match mode {
        moba_shared::PresentModeSetting::AutoVsync => PresentMode::AutoVsync,
        moba_shared::PresentModeSetting::Fifo => PresentMode::Fifo,
        moba_shared::PresentModeSetting::Mailbox => PresentMode::Mailbox,
        moba_shared::PresentModeSetting::AutoNoVsync => PresentMode::AutoNoVsync,
    }
}

#[inline]
fn set_text_if_changed(text: &mut Text, next: &str) {
    if text.as_str() != next {
        **text = next.to_string();
    }
}

fn main() {
    let (mut config, has_local_config) = load_client_config();
    let (items_config, has_local_items) = load_client_items_config();
    if let Some(build_addr) = option_env!("MOBA_SERVER_ADDR") {
        if !build_addr.trim().is_empty() {
            config.network.server_public_addr = build_addr.trim().to_string();
            config.network.server_bind_addr = build_addr.trim().to_string();
        }
    }
    if std::env::args().nth(2).is_none() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(101);
        config.network.client_id = (nanos % 900_000_000) + 1_000;
    }
    let has_cli_server = std::env::args().nth(1).is_some();
    let backend_client = BackendClient::new(
        config.network.backend_http_url.clone(),
        config.network.backend_ws_url.clone(),
    );
    apply_client_cli_overrides(&mut config.network);
    let tick_hz = config.network.server_tick_rate_hz;
    let substeps = config.physics.substeps;

    let (client, transport) = create_shared_renet_client(&config.network);

    let tuner = WeaponTuner {
        offset: Vec3::new(
            config.weapon_tuner.initial_offset.0,
            config.weapon_tuner.initial_offset.1,
            config.weapon_tuner.initial_offset.2,
        ),
        rotation: Vec3::new(
            config.weapon_tuner.initial_rotation_deg.0,
            config.weapon_tuner.initial_rotation_deg.1,
            config.weapon_tuner.initial_rotation_deg.2,
        ),
        scale: config.weapon_tuner.initial_scale,
    };

    let render_state = ClientRenderState::new_from_config(&config);
    let initial_hero_snapshot = {
        let h = config.active_hero(0);
        HeroSnapshot {
            hero_id: h.id.clone(),
            display_name: h.display_name.clone(),
            team: h.team,
            gold: h.starting_gold,
            level: 1,
            xp: 0,
            xp_into_level: 0,
            xp_for_next_level: config.combat.xp_thresholds_per_level[1],
            xp_gain_radius: h.xp_gain_radius,
            hp: h.max_hp,
            max_hp: h.max_hp,
            hp_regen_per_sec: h.hp_regen_per_sec,
            in_fountain: false,
            stamina: h.max_stamina,
            max_stamina: h.max_stamina,
            stamina_regen_per_sec: h.stamina_regen_per_sec,
            armor: h.armor,
            hero_scale: h.hero_scale,
            move_speed: config.soldier.run_speed * h.move_speed_multiplier,
            vision_range: h.vision_range,
            active_weapon: ActiveWeaponSlot::Primary,
            weapon_kind: h.weapon.weapon_kind,
            ammo_in_mag: h.weapon.magazine_size,
            magazine_size: h.weapon.magazine_size,
            fire_rate_secs: h.weapon.fire_rate_secs,
            reload_duration_secs: h.weapon.reload_duration_secs,
            weapon_damage: h.weapon.damage,
            projectile_speed: h.weapon.projectile_speed,
            weapon_max_range: h.weapon.max_range,
            grenade_kind: h.grenade.kind,
            grenade_charges: h.grenade.max_charges,
            grenade_max_charges: h.grenade.max_charges,
            grenade_recharge_remaining: 0.0,
            grenade_throw_duration_secs: h.grenade.throw_duration_secs,
            grenade_aoe_radius: h.grenade.aoe_radius,
            sonic_debuff_remaining: 0.0,
            sonic_debuff_total: 0.0,
            disarm_remaining: 0.0,
            last_hits: 0,
            denies: 0,
            assists: 0,
            kills: 0,
            deaths: 0,
            respawn_remaining: 0.0,
            inventory: Vec::new(),
            tp_slot: None,
            courier_hp: h.courier.max_hp,
            courier_max_hp: h.courier.max_hp,
            courier_is_dead: false,
            courier_respawn_remaining: 0.0,
            courier_order: CourierOrder::Idle,
            courier_in_fountain: true,
            courier_inventory: Vec::new(),
            stash: Vec::new(),
            shop_notice_seq: 0,
            shop_notice_text: String::new(),
            shop_notice_is_error: false,
            teleport_cooldown_remaining: 0.0,
            is_teleporting: false,
            teleport_progress: 0.0,
            shadow_blade_cooldown_remaining: 0.0,
            reflect_armor_cooldown_remaining: 0.0,
            bullet_immunity_cooldown_remaining: 0.0,
            null_pulse_cooldown_remaining: 0.0,
            sonar_reveal_cooldown_remaining: 0.0,
            kinetic_dash_cooldown_remaining: 0.0,
            is_invisible: false,
            invisibility_remaining: 0.0,
            is_reflect_armor_active: false,
            is_bullet_immune: false,
            is_cryo_debuffed: false,
            is_null_muted: false,
            is_sonar_revealed: false,
            is_target_tracked: false,
            vision_steal_debuff_stacks: 0,
            vision_steal_buff_stacks: 0,
            blast_mark_stacks: 0,
            pistol_slow_stacks: 0,
            static_conduit_stacks: 0,
            cauterize_stacks: 0,
            momentum_buff_stacks: 0,
            magnetic_lock_stacks: 0,
            magnetic_owned_max_stacks: 0,
            tremor_stacks: 0,
            is_reincarnating: false,
            simorgh_feather_remaining_secs: 0.0,
            active_buffs: Vec::new(),
        }
    };

    let (wgpu_settings, gpu_guard) = build_wgpu_settings_with_guard();
    let configured_present_mode = present_mode_from_config(config.performance.present_mode);
    let enable_render_diagnostics = config.telemetry.show_detailed_render_stats;
    let in_game_unfocused_fps = config.performance.in_game_unfocused_fps_cap;

    let mut app = App::new();
    app
        .set_error_handler(bevy::ecs::error::warn)
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: client_assets_dir().to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: config.window.title.clone(),
                        resolution: WindowResolution::new(config.window.width, config.window.height),
                        present_mode: configured_present_mode,
                        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                        ..default()
                    }),
                    ..default()
                })
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(wgpu_settings)),
                    ..default()
                }),
        )
        .insert_resource(gpu_guard)
        .add_systems(Startup, set_window_icon_system)
        .add_systems(Update, gpu_startup_guard_system)
        .insert_resource(DirectionalLightShadowMap {
            size: config.lighting.shadow_map_size,
        })
        .insert_resource(UserCameraCursorSettings::from_config(&config))
        .insert_resource(config)
        .insert_resource(items_config)
        .insert_resource(LocalConfigOverride {
            has_local_config,
            has_local_items,
        })
        .insert_state(AppScreenState::BootLoading)
        .insert_resource(BootTargetState(if has_cli_server {
            AppScreenState::InGame
        } else {
            AppScreenState::PreGame
        }))
        .init_resource::<GlobalPreloadedAssets>()
        .init_resource::<BootLoadingState>()
        .add_systems(OnEnter(AppScreenState::BootLoading), on_enter_boot_loading_system)
        .add_systems(
            Update,
            update_boot_loading_system.run_if(in_state(AppScreenState::BootLoading)),
        )
        .add_systems(OnExit(AppScreenState::BootLoading), on_exit_boot_loading_system)
        .insert_resource(backend_client)
        .add_plugins(PreGamePlugin)
        .add_plugins(demo_client::DemoHeroClientPlugin)
        .add_plugins(bot_match_client::BotMatchClientPlugin)
        .add_plugins(updater_client::ClientUpdaterPlugin)
        .add_plugins(ShopPlugin)
        .add_plugins(MobaAudioPlugin)
        .add_plugins((
            FrameTimeDiagnosticsPlugin::default(),
            EntityCountDiagnosticsPlugin::default(),
        ))
        .insert_resource(ClientNetwork { client, transport })
        .insert_resource(render_state)
        .insert_resource(ClientPhysicsPredictionState::new())
        .init_resource::<WeaponShowcaseStudio>()
        .insert_resource(WeaponAttachmentStatus {
            attached: false,
            attached_right_hand: false,
            hand_entity: None,
        })
        .insert_resource(tuner)
        .insert_resource(CameraShake { trauma: 0.0, roar_remaining_secs: 0.0, roar_total_secs: 0.0, roar_intensity: 0.0 })
        .insert_resource(LatestHeroSnapshot(initial_hero_snapshot))
        .insert_resource(LatestRemotePlayers::default())
        .insert_resource(LatestCreeps::default())
        .insert_resource(LatestCouriers::default())
        .insert_resource(InspectedUnit::default())
        .insert_resource(HeroClickMoveTarget::default())
        .insert_resource(RightClickDragBoxState::default())
        .init_resource::<PendingSimorghPickup>()
        .init_resource::<PendingBossRoarQueue>()
        .insert_resource(LatestTopBarState::default())
        .insert_resource(LatestHeroKillFeed::default())
        .insert_resource(WeatherLightningFlashState::default())
        .insert_resource(LatestScoreboard::default())
        .insert_resource(LatestTurrets::default())
        .insert_resource(LatestBarracks::default())
        .insert_resource(LatestAncients::default())
        .insert_resource(LatestActiveTeleports::default())
        .insert_resource(LatestMatchResult::default())
        .insert_resource(PostMatchFlowState::default())
        .insert_resource(ChatUiState::default())
        .insert_resource(ClientPingState::default())
        .insert_resource(LatestPauseState::default())
        .insert_resource(ClientTelemetryState::default())
        .insert_resource(FixedSoldierTransformHistory::default())
        .insert_resource(HeroModelAnimCache::default())
        .insert_resource(ClientMatchFlow {
            your_slot: None,
            snapshot: None,
            preview_hero_index: 0,
            spawned_preview_hero_index: None,
            map_loaded_reported: false,
            prev_phase: None,
            active_ticket_id: None,
            ticket_sent: false,
        })
        .insert_resource(ClientSpectatorState::default())
        .insert_resource(CameraControlState {
            free_look_target: None,
            camera_unlocked: false,
            current_cursor_lead: Vec3::ZERO,
            is_pointer_over_minimap: false,
            is_dragging_minimap: false,
            virtual_cursor_pos: None,
        })
        .add_plugins(MobaVfxPlugin)
        .add_plugins(MaterialPlugin::<OcclusionEdgeMaterial>::default())
        .add_plugins(MaterialPlugin::<TerrainCutoutMaterial>::default())
        .insert_resource(bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_secs_f64(1.0 / in_game_unfocused_fps),
            ),
        })
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .add_plugins(MobaSharedPhysicsPlugin {
            role: PhysicsRole::Client,
            tick_rate_hz: tick_hz,
            substeps,
        })
        .add_systems(
            OnEnter(AppScreenState::InGame),
            (on_enter_ingame_connect_system, setup_scene).chain(),
        )
        .add_systems(OnExit(AppScreenState::InGame), on_exit_ingame_system)
        .init_resource::<GrenadePreviewState>()
        .add_systems(
            PreUpdate,
            (
                grenade_preview_input_system,
                client_sample_input_system,
                client_urgent_input_flush_system,
            )
                .chain()
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            FixedUpdate,
            (
                client_flush_input_to_server_system,
                client_reconcile_fixed_system.after(moba_shared::MobaPhysicsSet::Simulate),
                record_soldier_fixed_transform_system.after(client_reconcile_fixed_system),
            )
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            PostUpdate,
            compensate_upper_body_hips_twist_system
                .after(bevy::app::AnimationSystems)
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            PreUpdate,
            apply_cursor_sensitivity_system.run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            Update,
            (
                (
                    load_gltf_and_build_graph,
                    attach_split_body_animation_graphs,
                    attach_weapon_to_left_hand,
                    weapon_live_calibration_system,
                    client_receive_snapshot_and_sync_system,
                    camera_follow_system,
                    grenade_preview_visual_system,
                    soldier_animation_player_system,
                    laser_sight_gizmo_system,
                    cursor_reticle_system,
                )
                    .chain(),
                (
                    target_visual_reaction_system,
                    environment_vfx_and_water_animation_system,
                    update_swing_rope_visual_system,
                    sync_toxic_pools_visual_system,
                    sync_grenade_zones_visual_system,
                    sync_electric_beams_visual_system,
                    gameplay_fx_system,
                    level_up_vfx_system,
                    boss_roar_shockwave_vfx_system,
                    roshan_pit_fire_flicker_system,
                    floating_world_popup_system,
                    death_screen_overlay_system,
                    ingame_exit_button_system,
                    sync_hud_phase_visibility_system,
                    spectator_controls_and_hud_system,
                ),
            )
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            Update,
            (
                (
                    sync_remote_players_system,
                    update_overhead_hero_bars_system,
                    sync_grenade_hit_bars_system,
                )
                    .chain(),
                (
                    update_map_object_labels_system,
                    minimap_interaction_system,
                    minimap_overlay_update_system,
                    fog_of_war_update_system,
                    occlusion_transparency_system,
                    optimize_tree_shadows_system,
                    water_shader_update_system,
                    waterfall_mist_particle_system,
                    animate_glb_waterfall_materials_system,
                    update_hero_hud_system,
                    update_hero_stamina_hud_system,
                    client_lobby_sync_system,
                    hero_preview_system,
                    update_weapon_showcase_studio_system,
                    match_overlay_ui_system,
                    update_hero_select_tooltip_system,
                ),
            )
                .after(camera_follow_system)
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            Update,
            (
                (sync_lane_creeps_system, update_overhead_creep_bars_system).chain(),
                sync_simorgh_feather_visuals_system,
                (sync_turrets_system, update_overhead_turret_bars_system).chain(),
                (sync_barracks_system, update_overhead_barracks_bars_system).chain(),
                (sync_ancients_system, update_overhead_ancients_bars_system).chain(),
                update_top_match_hud_system,
                day_night_cycle_system,
                end_of_match_overlay_system,
                client_chat_input_system,
                update_chat_ui_system,
                client_ping_input_system,
                update_ping_visuals_system,
                client_pause_input_system,
                update_pause_overlay_ui_system,
                update_telemetry_hud_system,
                sync_shop_context_and_network_system,
            )
                .after(sync_remote_players_system)
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            Update,
            (
                update_hero_kill_feed_system,
                minimap_remote_heroes_system,
            )
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            Update,
            (adaptive_ui_performance_mode_system, sync_couriers_system, update_overhead_courier_bars_system, courier_manual_move_input_system, update_inventory_world_drop_target_system, hover_ally_highlight_system, animate_move_click_arrows_system, update_scoreboard_ui_system, sync_audio_context_system, teleport_preview_and_input_system.before(minimap_interaction_system), sync_active_teleports_visual_system, sync_invisibility_visual_system, sync_tactical_aura_snapshots_system, sync_biome_walkers_system)
                .run_if(in_state(AppScreenState::InGame)),
        )
        .add_systems(
            PostUpdate,
            (
                align_weapon_horizontally_system,
                align_other_weapons_horizontally_system,
            )
                .after(compensate_upper_body_hips_twist_system)
                .before(TransformSystems::Propagate)
                .run_if(in_state(AppScreenState::InGame)),
        )
;
    if enable_render_diagnostics {
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    app.run();
}

#[derive(Resource)]
struct LocalConfigOverride {
    has_local_config: bool,
    has_local_items: bool,
}

#[derive(Resource)]
struct ClientNetwork {
    client: RenetClient,
    transport: NetcodeClientTransport,
}

#[derive(Resource)]
struct WeaponTuner {
    offset: Vec3,
    rotation: Vec3,
    scale: f32,
}

// -----------------------------------------------------------------------------
// استیت‌ها، منابع و کامپوننت‌های محیطی و VFX
// -----------------------------------------------------------------------------

#[derive(Component)]
struct SoldierMarker;

#[derive(Component)]
struct LowerBodyAnimationPlayer;

#[derive(Component)]
struct UpperBodyAnimationPlayer;

#[derive(Component)]
struct SoldierHipsBone;

#[derive(Component)]
struct SoldierSpineRootBone;

#[derive(Component)]
struct MobaCamera;

#[derive(Component)]
struct WeaponRoot;

#[derive(Component)]
struct AttachedWeaponKind {
    hero_id: String,
    active_kind: WeaponKind,
}

#[derive(Component)]
struct PrimaryWeaponVisualSlot;

#[derive(Component)]
struct PistolWeaponVisualSlot;

#[derive(Component)]
struct MuzzlePoint;

#[derive(Component)]
struct LaserBeamCore;

#[derive(Component)]
struct LaserBeamGlow;

#[derive(Component)]
struct LaserPulseBead {
    phase: f32,
}

#[derive(Component)]
struct LaserImpactDot;

#[derive(Component)]
struct LaserImpactRing;

#[derive(Component)]
struct ReticleRoot {
    current_spread_px: f32,
}

#[derive(Component)]
struct ReticleOuterRing;

#[derive(Component)]
struct ReticleInnerRing;

#[derive(Component)]
struct ReticleCenterDot;

#[derive(Component)]
enum ReticleTickDir {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Component)]
struct ReticlePickupHint;

#[derive(Component)]
struct MapObjectLabel {
    target_entity: Entity,
    world_offset: Vec3,
}

#[derive(Component)]
struct VisualTarget {
    index: usize,
    max_hp: f32,
    hp: f32,
    hit_flash_timer: f32,
    base_pos: Vec3,
    base_scale: Vec3,
    base_color: Color,
    is_dead: bool,
    is_server_visible: bool,
}

#[derive(Resource, Clone)]
#[allow(dead_code)]
struct SharedFxAssets {
    bullet_mesh: Handle<Mesh>,
    bullet_mat: Handle<StandardMaterial>,
    muzzle_flash_mesh: Handle<Mesh>,
    muzzle_flash_mat: Handle<StandardMaterial>,
    shell_mesh: Handle<Mesh>,
    shell_mat: Handle<StandardMaterial>,
    dust_mesh: Handle<Mesh>,
    dust_mat: Handle<StandardMaterial>,
    water_droplet_mesh: Handle<Mesh>,
    water_droplet_mat: Handle<StandardMaterial>,
    level_up_pillar_mesh: Handle<Mesh>,
    level_up_ring_mesh: Handle<Mesh>,
    level_up_spark_mesh: Handle<Mesh>,
    level_up_pillar_mat: Handle<StandardMaterial>,
    level_up_spark_mat: Handle<StandardMaterial>,
    coin_mesh: Handle<Mesh>,
    coin_mat: Handle<StandardMaterial>,
    grenade_mesh: Handle<Mesh>,
    grenade_mat: Handle<StandardMaterial>,
    grenade_led_mesh: Handle<Mesh>,
    creep_rifle_parts: Vec<(Handle<Mesh>, Transform, bool)>,
    creep_rifle_body_dawn: Handle<StandardMaterial>,
    creep_rifle_accent_dawn: Handle<StandardMaterial>,
    creep_rifle_body_dusk: Handle<StandardMaterial>,
    creep_rifle_accent_dusk: Handle<StandardMaterial>,
    creep_rifle_body_neutral: Handle<StandardMaterial>,
    creep_rifle_accent_neutral: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MountainVisualMarker {
    shadows_optimized: bool,
}

#[derive(Component)]
struct NetworkBulletVisual {
    server_id: u64,
    velocity: Vec3,
    visual_offset: Vec3,
    visual_offset_blend: f32,
}

#[derive(Component)]
#[allow(dead_code)]
struct NetworkGrenadeVisual {
    server_id: u64,
    kind: GrenadeKind,
    spawn_time: f32,
    hits_remaining: u32,
    max_hits: u32,
    effect_rgb: (f32, f32, f32),
    visual_scale: f32,
    body_mat: Handle<vfx_client::GrenadeBodyMaterial>,
    aura_mat: Handle<vfx_client::GrenadeAuraMaterial>,
    trail_accum: f32,
    pulse_accum: f32,
}

#[derive(Component)]
struct GrenadeBlinkLed {
    mat: Handle<StandardMaterial>,
    color_rgb: (f32, f32, f32),
    was_on: bool,
}

#[derive(Component)]
struct GrenadeHitBarUi {
    server_id: u64,
}

#[derive(Component)]
struct GrenadeHitDash {
    server_id: u64,
    index: u32,
}

#[derive(Component)]
struct ExplosionSmokeParticle {
    vel: Vec3,
    timer: Timer,
    start_scale: f32,
    end_scale: f32,
}

#[derive(Component)]
struct MuzzleFlash {
    timer: Timer,
}

/// کامپوننت انیمیشن جریان سطح آب و رگه‌های کف روی رودخانه و برکه‌ها
#[derive(Component)]
struct FlowingWaterStreak {
    origin: Vec3,
    travel_vec: Vec3,
    cycle_secs: f32,
    phase: f32,
}

/// کامپوننت انیمیشن ریزش آبشار
#[derive(Component)]
struct CascadingWaterfallSheet {
    top_pos: Vec3,
    drop_height: f32,
    speed: f32,
    phase: f32,
}

/// کامپوننت حلقه‌های موج آب (هم در پای آبشارها و هم هنگام راه رفتن بازیکن در آب)
#[derive(Component)]
struct WaterfallMistEmitter {
    base_pos: Vec3,
    width: f32,
    timer: Timer,
}

#[derive(Component)]
struct SwingPulleyWheel {
    spin_speed: f32,
}

#[derive(Component)]
struct ToxicPoolVisual {
    id: u64,
    mat_handle: Handle<ToxicPoolMaterial>,
    bubble_timer: f32,
}

#[derive(Component)]
struct ToxicBubbleParticle {
    vel: Vec3,
    timer: Timer,
}

#[derive(Component)]
struct ElectricBeamVisual {
    id: u64,
    is_flame: bool,
    mesh_handle: Handle<Mesh>,
    flame_mat: Option<Handle<FlameBeamMaterial>>,
    muzzle_light: Option<Entity>,
    impact_light: Option<Entity>,
    particle_emit_timer: f32,
}

#[derive(Component)]
struct SwingRopeVisual {
    mesh_handle: Handle<Mesh>,
}

#[derive(Component)]
struct SwingRingIndicator {
    pulse_speed: f32,
    base_scale: f32,
    emissive_rgb: (f32, f32, f32),
    mat_handle: Handle<StandardMaterial>,
}

#[derive(Component)]
struct WaterfallMistParticle {
    vel: Vec3,
    timer: Timer,
    start_scale: f32,
    end_scale: f32,
}

#[derive(Resource)]
#[allow(dead_code)]
struct SharedWaterFoamTexture(Handle<Image>);

#[derive(Component)]
struct GlbAnimatedWaterTag {
    is_waterfall: bool,
}

#[derive(Component)]
struct WaterRippleRing {
    timer: Timer,
    start_scale: f32,
    end_scale: f32,
}

/// کامپوننت چرخش و شناور بودن کریستال‌های باستانی و برج‌ها
#[derive(Component)]
struct AnimatedCrystalCore {
    base_y: f32,
    bob_amp: f32,
    bob_speed: f32,
    rot_speed: f32,
    phase: f32,
}

/// کامپوننت ذرات معلق جادویی، شب‌تاب‌های جنگل و مه دره
#[derive(Component)]
struct AmbientFloatingMote {
    base_pos: Vec3,
    drift_amp: Vec3,
    freq: f32,
    phase: f32,
}

#[derive(Resource)]
struct WeaponAttachmentStatus {
    attached: bool,
    attached_right_hand: bool,
    hand_entity: Option<Entity>,
}

#[derive(Resource)]
struct CameraShake {
    trauma: f32,
    roar_remaining_secs: f32,
    roar_total_secs: f32,
    roar_intensity: f32,
}

const MINIMAP_MARGIN_PX: f32 = 16.0;
const MINIMAP_WIDTH_PX: f32 = 272.0;
const MINIMAP_HEIGHT_PX: f32 = 192.0;
const MINIMAP_TEX_W: u32 = 544;
const MINIMAP_TEX_H: u32 = 384;

#[derive(Resource)]
struct CameraControlState {
    free_look_target: Option<Vec3>,
    camera_unlocked: bool,
    current_cursor_lead: Vec3,
    is_pointer_over_minimap: bool,
    is_dragging_minimap: bool,
    virtual_cursor_pos: Option<Vec2>,
}

#[derive(Component)]
struct MinimapSoldierDot;

#[derive(Component)]
struct MinimapTargetDot {
    index: usize,
}

#[derive(Component)]
struct MinimapCameraBox;

#[derive(Component)]
struct MinimapRoot;

#[derive(Component)]
struct MinimapCreepDot {
    creep_id: u64,
}

#[derive(Resource)]
struct LatestHeroSnapshot(HeroSnapshot);

#[derive(Component)]
struct LevelUpVfx {
    timer: Timer,
    is_ring: bool,
}

struct PendingBossRoarFx {
    pos: Vec3,
    ground_y: f32,
    shockwave_radius: f32,
    shockwave_duration_secs: f32,
    air_wave_color_rgb: (f32, f32, f32),
    air_wave_alpha: f32,
    dust_count: usize,
    dust_color_rgb: (f32, f32, f32),
    dust_alpha: f32,
    dust_speed_min: f32,
    dust_speed_max: f32,
    dust_lifetime_secs: f32,
}

#[derive(Resource, Default)]
struct PendingBossRoarQueue(Vec<PendingBossRoarFx>);

#[derive(Component)]
struct BossRoarShockwaveVfx {
    timer: Timer,
    max_radius: f32,
    is_dome: bool,
    base_alpha: f32,
    mat_handle: Handle<StandardMaterial>,
}

#[derive(Component)]
struct BossRoarDustPuff {
    timer: Timer,
    vel: Vec3,
    base_scale: f32,
    max_scale: f32,
    base_alpha: f32,
    mat_handle: Handle<StandardMaterial>,
}

#[derive(Component)]
struct HeroHudHeaderText;

#[derive(Component)]
struct HeroHudGoldText;

#[derive(Component)]
struct HeroHudKdaText;

#[derive(Component)]
struct HeroHudLevelText;

#[derive(Component)]
struct HeroHudXpLabelText;

#[derive(Component)]
struct HeroHudXpSegment {
    index: usize,
}

#[derive(Component)]
struct HeroHpBarFill;

#[derive(Component)]
struct HeroHpBarText;

#[derive(Component)]
struct HeroStaminaBarFill;

#[derive(Component)]
struct HeroStaminaBarText;

#[derive(Component)]
struct HeroStatDmgText;

#[derive(Component)]
struct HeroStatRateText;

#[derive(Component)]
struct HeroStatRangeText;

#[derive(Component)]
struct HeroStatArmorText;

#[derive(Component)]
struct HeroStatSpeedText;

#[derive(Component)]
struct HeroStatVisionText;

#[derive(Component)]
struct HeroStatAmmoText;

#[derive(Component)]
struct HeroStatGrenadeText;

#[derive(Component)]
struct TreeVisualMarker {
    shadows_optimized: bool,
}

#[derive(Component)]
struct RoshanPitVisualRoot;

#[derive(Component)]
struct RoshanPitFireLight {
    base_intensity: f32,
    phase: f32,
}

#[derive(Component)]
struct RoshanPitFireFlame {
    base_scale: Vec3,
    phase: f32,
}

#[derive(Component)]
struct VisionOccludable {
    half_extents: Vec3,
    is_faded: bool,
}

#[derive(ShaderType, Debug, Clone)]
struct OcclusionEdgeUniforms {
    base_color: Vec4,
    edge_color: Vec4,
    params: Vec4,
    camera_pos: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct OcclusionEdgeMaterial {
    #[uniform(0)]
    uniforms: OcclusionEdgeUniforms,
}

impl Material for OcclusionEdgeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/occlusion_edge.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

#[derive(ShaderType, Debug, Clone)]
struct TerrainCutoutUniforms {
    camera_pos: Vec4,
    hero_pos: Vec4,
    edge_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct TerrainCutoutMaterial {
    #[uniform(0)]
    uniforms: TerrainCutoutUniforms,
}

impl Material for TerrainCutoutMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/terrain_cutout.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

#[derive(Component)]
struct CanyonTerrainVisualMarker;

#[derive(Component)]
struct CanyonTerrainCutoutState {
    original_handle: Handle<StandardMaterial>,
    cutout_handle: Handle<TerrainCutoutMaterial>,
    progress: f32,
}

#[derive(Component)]
struct OccludedMaterialState {
    original_handle: Handle<StandardMaterial>,
    edge_handle: Handle<OcclusionEdgeMaterial>,
    progress: f32,
}

#[derive(Resource)]
struct FogOfWarState {
    shared: SharedFogOfWar,
    alpha_grid: Vec<f32>,
    blurred_target: Vec<f32>,
    blur_scratch: Vec<f32>,
    clear_mask: Vec<bool>,
    target_dirty: bool,
    is_fading: bool,
    fog_image: Handle<Image>,
}

#[derive(Resource)]
struct SoldierGltfHandle {
    model_path: String,
    handle: Handle<Gltf>,
}

#[derive(Resource)]
struct SoldierAnimationAssets {
    model_path: String,
    hero_id: String,
    graph_handle: Handle<AnimationGraph>,
    nodes: HashMap<String, AnimationNodeIndex>,
    durations: HashMap<String, f32>,
}

impl SoldierAnimationAssets {
    fn require_node(&self, anim_name: &str) -> AnimationNodeIndex {
        *self.nodes.get(anim_name).unwrap_or_else(|| {
            panic!(
                "خطای بحرانی: کلیپ انیمیشن '{}' درون فایل GLB پیدا نشد!",
                anim_name
            )
        })
    }

    fn get_or_fallback(&self, anim_name: &str, fallback: &str) -> AnimationNodeIndex {
        if let Some(&node) = self.nodes.get(anim_name) {
            node
        } else {
            self.require_node(fallback)
        }
    }

    fn clip_duration(&self, anim_name: &str) -> Option<f32> {
        self.durations.get(anim_name).copied()
    }
}

#[derive(Resource)]
struct ClientRenderState {
    soldier_pos: Vec3,
    soldier_facing_dir: Vec3,
    aim_world_dir: Vec3,
    aim_hit_pos: Vec3,
    laser_hit_pos: Vec3,
    aim_locked_on_enemy: bool,
    hovered_creep_id: Option<u64>,
    hovered_turret_index: Option<usize>,
    hovered_barracks_index: Option<usize>,
    hovered_ancient_index: Option<usize>,
    current_locomotion: String,
    previous_lower_anim: String,
    previous_upper_anim: String,
    neutral_hips_twist: Option<Quat>,
    smoothed_aim_pitch: f32,
    upper_action: UpperBodyAction,
    traversal_active: bool,
    traversal_anim_name: String,
    traversal_duration: f32,
    swing_pulley_pos: Option<Vec3>,
    swing_throw_progress: f32,
    toxic_pools: Vec<moba_shared::ToxicPoolSnapshot>,
    grenade_zones: Vec<GrenadeZoneSnapshot>,
    electric_beams: Vec<moba_shared::ElectricBeamSnapshot>,
    is_dead: bool,
    is_reincarnating: bool,
    death_anim_name: String,
    simorgh_feather_drop: Option<moba_shared::SimorghFeatherDropSnapshot>,
    in_water: bool,
    #[allow(dead_code)]
    local_wade_ripple_timer: f32,
    fx_rng_seed: u32,
}

impl ClientRenderState {
    fn new_from_config(config: &GameConfig) -> Self {
        let spawn_pos = Vec3::new(
            config.soldier.spawn_pos.0,
            config.soldier.spawn_pos.1,
            config.soldier.spawn_pos.2,
        );
        let aim_dir = Vec3::new(
            config.soldier.initial_aim_dir.0,
            config.soldier.initial_aim_dir.1,
            config.soldier.initial_aim_dir.2,
        )
        .normalize();
        let aim_hit = Vec3::new(
            config.soldier.initial_aim_hit_pos.0,
            config.soldier.initial_aim_hit_pos.1,
            config.soldier.initial_aim_hit_pos.2,
        );
        Self {
            soldier_pos: spawn_pos,
            soldier_facing_dir: aim_dir,
            aim_world_dir: aim_dir,
            aim_hit_pos: aim_hit,
            laser_hit_pos: aim_hit,
            aim_locked_on_enemy: false,
            hovered_creep_id: None,
            hovered_turret_index: None,
            hovered_barracks_index: None,
            hovered_ancient_index: None,
            current_locomotion: "idle".to_string(),
            previous_lower_anim: String::new(),
            previous_upper_anim: String::new(),
            neutral_hips_twist: None,
            smoothed_aim_pitch: 0.0,
            upper_action: UpperBodyAction::None,
            traversal_active: false,
            traversal_anim_name: String::new(),
            traversal_duration: 0.0,
            swing_pulley_pos: None,
            swing_throw_progress: 0.0,
            toxic_pools: Vec::new(),
            grenade_zones: Vec::new(),
            electric_beams: Vec::new(),
            is_dead: false,
            is_reincarnating: false,
            death_anim_name: String::new(),
            simorgh_feather_drop: None,
            in_water: false,
            local_wade_ripple_timer: 0.0,
            fx_rng_seed: 123456789,
        }
    }

    fn next_fx_rand(&mut self) -> f32 {
        self.fx_rng_seed = self
            .fx_rng_seed
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        (self.fx_rng_seed as f32) / (u32::MAX as f32)
    }
}

/// بررسی وجود فایل مدل ۳بعدی `.glb` در پوشه `assets`؛ اگر فایل وجود داشته باشد به‌صورت خودکار جایگزین مش پیش‌فرض Bevy می‌شود
/// مسیر یکتای دایرکتوری assets:
/// - در حالت توسعه (cargo run -p moba_client): دقیقاً `moba_client/assets`
/// - در نسخه عملیاتی (اجرای مستقیم exe): دقیقاً `assets` کنار فایل اجرایی
pub fn client_assets_dir() -> std::path::PathBuf {
    let manifest_assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    if manifest_assets.is_dir() {
        return manifest_assets;
    }
    if let Ok(cwd) = std::env::current_dir() {
        for rel in ["moba_client/assets", "assets"] {
            let candidate = cwd.join(rel);
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    panic!(
        "خطای بحرانی: دایرکتوری moba_client/assets در مسیر '{}' پیدا نشد!",
        manifest_assets.display()
    );
}

fn custom_glb_exists(model_path: &str) -> bool {
    if model_path.trim().is_empty() {
        return false;
    }
    client_assets_dir().join(model_path).is_file()
}

fn check_glb_exists(label: &str, model_path: &str) -> bool {
    let full_path = client_assets_dir().join(model_path);
    if full_path.is_file() {
        true
    } else {
        error!(
            "فایل مدل GLB ({}) در مسیر '{}' پیدا نشد!",
            label,
            full_path.display()
        );
        false
    }
}

fn model_transform_to_bevy(t: &ModelTransformConfig) -> Transform {
    Transform {
        translation: Vec3::new(t.location.0, t.location.1, t.location.2),
        rotation: Quat::from_euler(
            EulerRot::YXZ,
            t.rotation.1.to_radians(),
            t.rotation.0.to_radians(),
            t.rotation.2.to_radians(),
        ),
        scale: Vec3::new(t.scale.0, t.scale.1, t.scale.2),
    }
}

fn glb_model_bundle(
    asset_server: &AssetServer,
    model_path: &str,
    _model_transform: &ModelTransformConfig,
) -> (WorldAssetRoot, Transform, Visibility) {
    let scene_handle = asset_server.load(format!("{}#Scene0", model_path));
    (
        WorldAssetRoot(scene_handle),
        Transform::IDENTITY,
        Visibility::Visible,
    )
}

fn spawn_map_object_label(
    commands: &mut Commands,
    show_labels: bool,
    target_entity: Entity,
    label_text: &str,
    y_offset: f32,
) {
    if !show_labels {
        return;
    }
    commands.spawn((
        MapObjectLabel {
            target_entity,
            world_offset: Vec3::new(0.0, y_offset, 0.0),
        },
        Node {
            position_type: PositionType::Absolute,
            left: px(0.0),
            top: px(0.0),
            padding: UiRect::axes(px(5.0), px(2.0)),
            border_radius: BorderRadius::all(px(4.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.75)),
        Visibility::Hidden,
        children![(
            Text::new(label_text),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.97, 1.0)),
        )],
    ));
}

// -----------------------------------------------------------------------------
// راه‌اندازی صحنه، نورپردازی سایه‌دار، برکه‌های طبیعی، آبشارها و جنگل انبوه
// -----------------------------------------------------------------------------

#[derive(Resource)]
struct GameSceneInitialized;

fn on_enter_ingame_connect_system(
    mut config: ResMut<GameConfig>,
    mut net: ResMut<ClientNetwork>,
    mut pending: ResMut<PendingMatchConnection>,
    mut post_match: ResMut<PostMatchFlowState>,
    mut match_flow: ResMut<ClientMatchFlow>,
    mut match_result: ResMut<LatestMatchResult>,
    mut spectator: ResMut<ClientSpectatorState>,
    mut camera_control: ResMut<CameraControlState>,
    mut tuner: ResMut<WeaponTuner>,
    mut cam_q: Query<&mut Camera, With<MobaCamera>>,
) {
    post_match.started = false;
    post_match.countdown_secs = POST_MATCH_COUNTDOWN_SECS;
    for mut cam in &mut cam_q {
        cam.is_active = true;
    }
    if let Some(info) = pending.0.take() {
        config.network.server_public_addr = info.server_addr.clone();
        config.network.server_bind_addr = info.server_addr;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(101);
        config.network.client_id = (nanos % 900_000_000) + 1_000;
        let (client, transport) = create_shared_renet_client(&config.network);
        net.client = client;
        net.transport = transport;
        match_flow.your_slot = None;
        match_flow.snapshot = None;
        match_flow.map_loaded_reported = false;
        match_flow.prev_phase = None;
        match_flow.active_ticket_id = Some(info.ticket_id);
        match_flow.ticket_sent = false;
        match_result.0 = None;
        tuner.offset = Vec3::new(
            config.weapon_tuner.initial_offset.0,
            config.weapon_tuner.initial_offset.1,
            config.weapon_tuner.initial_offset.2,
        );
        tuner.rotation = Vec3::new(
            config.weapon_tuner.initial_rotation_deg.0,
            config.weapon_tuner.initial_rotation_deg.1,
            config.weapon_tuner.initial_rotation_deg.2,
        );
        tuner.scale = config.weapon_tuner.initial_scale;
        spectator.is_spectator = info.is_spectator;
        spectator.camera_mode = SpectatorCameraMode::FreeCamera;
        spectator.chase_slot_index = None;
        spectator.directed_focus_slot = None;
        spectator.directed_switch_cooldown = 0.0;
        let base_cam_dist = Vec3::new(
            config.camera.offset.0,
            config.camera.offset.1,
            config.camera.offset.2,
        )
        .length()
        .max(0.01);
        spectator.zoom_distance = base_cam_dist.clamp(
            config.spectator.free_camera_min_zoom,
            config.spectator.free_camera_max_zoom,
        );
        spectator.playback = None;
        spectator.last_fog_mode = None;
        spectator.last_fog_mask.clear();
        spectator.is_scrubbing_timeline = false;
        if info.is_spectator {
            camera_control.camera_unlocked = true;
            camera_control.free_look_target = Some(Vec3::ZERO);
        } else {
            camera_control.camera_unlocked = false;
            camera_control.free_look_target = None;
        }
    }
}

#[derive(Component)]
struct InGameExitMenuBtn;

fn spawn_ingame_exit_button_ui(commands: &mut Commands) {
    commands
        .spawn((
            UiButton,
            Hovered::default(),
            InGameExitMenuBtn,
            GlobalZIndex(210),
            Node {
                position_type: PositionType::Absolute,
                top: px(12.0),
                left: px(136.0),
                padding: UiRect::axes(px(12.0), px(6.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(6.0),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(8.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.95, 0.34, 0.36, 0.85)),
            BackgroundColor(Color::srgba(0.18, 0.05, 0.07, 0.88)),
        ))
        .with_children(|btn| {
            btn.spawn((
                Node {
                    width: px(8.0),
                    height: px(8.0),
                    border_radius: BorderRadius::all(px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.96, 0.35, 0.38)),
            ));
            btn.spawn((
                Text::new("EXIT"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    // آمار K / D / A و LH / DN زیر دکمه‌های KEYS و EXIT در بالا سمت چپ تصویر (سبک Dota 2)
    commands
        .spawn((
            Pickable::IGNORE,
            GlobalZIndex(205),
            Node {
                position_type: PositionType::Absolute,
                top: px(48.0),
                left: px(16.0),
                padding: UiRect::axes(px(10.0), px(5.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                border: UiRect::all(px(1.0)),
                border_radius: BorderRadius::all(px(6.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.36, 0.52, 0.66, 0.65)),
            BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.86)),
        ))
        .with_children(|bar| {
            bar.spawn((
                HeroHudKdaText,
                Text::new("0 / 0 / 0   |   0 / 0"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.88, 0.93, 0.98)),
            ));
        });
}

fn on_exit_ingame_system(
    mut commands: Commands,
    mut net: ResMut<ClientNetwork>,
    mut audio_ctx: ResMut<AudioFrameContext>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut spectator: ResMut<ClientSpectatorState>,
    mut remote_players: ResMut<LatestRemotePlayers>,
    mut creeps: ResMut<LatestCreeps>,
    mut couriers: ResMut<LatestCouriers>,
    remote_vis_q: Query<Entity, With<RemotePlayerVisual>>,
    mut cam_q: Query<&mut Camera, With<Camera3d>>,
    mut cursor_q: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    spectator.is_spectator = false;
    spectator.playback = None;
    spectator.last_fog_mode = None;
    spectator.last_fog_mask.clear();
    spectator.is_scrubbing_timeline = false;
    remote_players.0.clear();
    creeps.0.clear();
    couriers.0.clear();
    for ent in &remote_vis_q {
        safe_despawn(&mut commands, ent);
    }
    net.client.disconnect();
    net.transport.disconnect();
    audio_ctx.in_game = false;
    audio_ctx.in_hero_select = false;
    audio_ctx.active_beams.clear();
    audio_ctx.sonic_debuff_remaining = 0.0;
    audio_ctx.sonic_debuff_total = 0.0;
    audio_ctx.active_grenade_zones.clear();
    audio_ctx.active_courier_pos = None;
    audio_ctx.running_creeps_nearest_pos = None;
    audio_ctx.running_creeps_count = 0;
    audio_ctx.swing_in_air = false;
    audio_ctx.traversal_active = false;
    audio_ctx.current_weather = None;
    audio_q.0.clear();
    for mut cam in &mut cam_q {
        cam.is_active = false;
    }
    for mut copt in &mut cursor_q {
        copt.visible = true;
    }
}

fn sync_hud_phase_visibility_system(
    match_flow: Res<ClientMatchFlow>,
    spectator: Res<ClientSpectatorState>,
    mut minimap_q: Query<&mut Visibility, (With<MinimapRoot>, Without<HeroHudRoot>, Without<SoldierMarker>)>,
    mut hero_hud_q: Query<&mut Visibility, (With<HeroHudRoot>, Without<MinimapRoot>, Without<SoldierMarker>)>,
    mut soldier_q: Query<&mut Visibility, (With<SoldierMarker>, Without<MinimapRoot>, Without<HeroHudRoot>)>,
) {
    let in_game = match_flow.is_in_game();
    let want_minimap = if in_game {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut minimap_q {
        if *vis != want_minimap {
            *vis = want_minimap;
        }
    }
    let want_hero_hud = if in_game {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut hero_hud_q {
        if *vis != want_hero_hud {
            *vis = want_hero_hud;
        }
    }
    let want_soldier = if spectator.is_spectator {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut vis in &mut soldier_q {
        if *vis != want_soldier {
            *vis = want_soldier;
        }
    }
}

fn ingame_exit_button_system(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    backend: Res<BackendClient>,
    pregame_state: Res<PreGameSessionState>,
    demo_session: Res<demo_client::ActiveDemoSession>,
    spectator: Res<ClientSpectatorState>,
    match_result: Res<LatestMatchResult>,
    mut next_screen: ResMut<NextState<AppScreenState>>,
    mut exit_btn_q: Query<(&Hovered, &mut BackgroundColor), With<InGameExitMenuBtn>>,
) {
    let mut want_exit = (match_result.0.is_some() || demo_session.is_active || spectator.is_spectator)
        && keys.just_pressed(KeyCode::Escape);
    let left_clicked = mouse.just_pressed(MouseButton::Left);
    for (hovered, mut bg) in &mut exit_btn_q {
        if hovered.get() {
            bg.0 = Color::srgba(0.32, 0.08, 0.11, 0.96);
            if left_clicked {
                want_exit = true;
            }
        } else {
            bg.0 = Color::srgba(0.18, 0.05, 0.07, 0.88);
        }
    }
    if want_exit {
        if !demo_session.is_active && !spectator.is_spectator && match_result.0.is_none() {
            if let Some(ref tok) = pregame_state.access_token {
                backend.disconnect_match(tok.clone());
            }
        }
        next_screen.set(AppScreenState::PreGame);
    }
}

fn setup_scene(
    mut commands: Commands,
    initialized: Option<Res<GameSceneInitialized>>,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut water_materials: ResMut<Assets<WaterSurfaceMaterial>>,
    mut vfx_queue: ResMut<VfxEventQueue>,
) {
    if initialized.is_some() {
        return;
    }
    commands.insert_resource(GameSceneInitialized);
    let spawn_pos = Vec3::new(
        config.soldier.spawn_pos.0,
        config.soldier.spawn_pos.1,
        config.soldier.spawn_pos.2,
    );
    let cam_offset = Vec3::new(
        config.camera.offset.0,
        config.camera.offset.1,
        config.camera.offset.2,
    );
    let msaa = match config.lighting.msaa_samples {
        1 => Msaa::Off,
        2 => Msaa::Sample2,
        4 => Msaa::Sample4,
        8 => Msaa::Sample8,
        other => panic!("lighting.msaa_samples نامعتبر است: {}", other),
    };
    let mut cam_cmds = commands.spawn((
        Camera3d::default(),
        msaa,
        Hdr,
        HanabiMainCamera,
        MobaCamera,
        DistanceFog {
            color: Color::srgba(0.68, 0.76, 0.84, 1.0),
            directional_light_color: Color::srgba(1.0, 0.92, 0.78, 0.45),
            directional_light_exponent: 24.0,
            falloff: FogFalloff::Linear {
                start: 85.0,
                end: 290.0,
            },
        },
        Transform::from_translation(spawn_pos + cam_offset).looking_at(spawn_pos, Vec3::Y),
    ));
    if config.lighting.bloom_enabled {
        cam_cmds.insert(Bloom::NATURAL);
    }

    // خورشید طلایی-کوهستانی همراه با سایه‌های واقعی ۴ آبشاری (Cascaded Shadow Maps) و Contact Shadows
    let light_pos = Vec3::new(
        config.lighting.directional_pos.0,
        config.lighting.directional_pos.1,
        config.lighting.directional_pos.2,
    );
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.88),
            illuminance: config.lighting.directional_illuminance,
            shadow_maps_enabled: true,
            contact_shadows_enabled: false,
            affects_lightmapped_mesh_diffuse: true,
            shadow_depth_bias: config.lighting.directional_shadow_depth_bias,
            shadow_normal_bias: config.lighting.directional_shadow_normal_bias,
            ..default()
        },
        Transform::from_translation(light_pos).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: config.performance.shadow_num_cascades,
            minimum_distance: config.performance.shadow_min_distance,
            maximum_distance: config.performance.shadow_max_distance,
            first_cascade_far_bound: config.performance.shadow_first_cascade_far_bound,
            overlap_proportion: config.performance.shadow_overlap_proportion,
        }
        .build(),
    ));

    let amb_c = config.lighting.ambient_color_rgb;
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(amb_c.0, amb_c.1, amb_c.2),
        brightness: config.lighting.ambient_brightness,
        affects_lightmapped_meshes: true,
    });

    // ۱. بستر سنگی عمیق و دریای ابر و مه پیرامون جزیره معلق (مطابق تصویر مرجع)
    let g_c = config.lighting.ground_color_rgb;
    commands.spawn((
        Mesh3d(
            meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(config.map.map_dimensions.0 * 1.35, config.map.map_dimensions.1 * 1.35),
            ),
        ),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(g_c.0, g_c.1, g_c.2),
            perceptual_roughness: config.lighting.ground_roughness,
            ..default()
        })),
        Transform::from_xyz(0.0, config.lighting.ground_y, 0.0),
    ));
    commands.spawn(ground_physics_bundle(&config));



    let foam_noise_handle = images.add(bake_water_foam_noise_texture());
    commands.insert_resource(SharedWaterFoamTexture(foam_noise_handle.clone()));

    // ۲. سطوح ارتفاعی زمین، حوضچه‌های برکه و پایگاه‌های دایره‌ای غرب (Dawn) و شرق (Dusk)
    for plat in &config.map.terrains {
        let size = Vec3::new(plat.size.0, plat.size.1, plat.size.2);
        let c = plat.color_rgb;
        let mut ent_cmds = commands.spawn((
            terrain_platform_physics_bundle(&config, plat),
            Visibility::Visible,
            vfx_client::SnowSurfaceRoot,
        ));
        let ent = ent_cmds.id();

        if custom_glb_exists(&plat.model_path) {
            ent_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &plat.model_path,
                    &plat.model_transform,
                ));
            });
        } else if plat.id == "terrain_center_mid_strip" {
            let canyon = &config.map.canyon;
            let (canyon_terrain_mesh, canyon_river_mesh) = build_canyon_terrain_and_river_meshes(canyon, &config.map.biome);
            let offset_y = -plat.model_transform.location.1;
            let wc = canyon.water_color_rgb;
            let fc = canyon.foam_color_rgb;
            let fdir = Vec2::new(canyon.flow_dir.0, canyon.flow_dir.1).normalize_or_zero();
            let river_mat = water_materials.add(WaterSurfaceMaterial {
                uniforms: WaterUniforms {
                    base_color: Vec4::new(wc.0, wc.1, wc.2, 0.90),
                    foam_color: Vec4::new(fc.0, fc.1, fc.2, 1.0),
                    flow_and_params: Vec4::new(fdir.x, fdir.y, 0.0, 3.0),
                    camera_pos: Vec4::new(0.0, 23.0, 17.5, 0.22),
                    player_ripple: Vec4::new(0.0, 0.0, 0.0, -1.0),
                },
                foam_tex: foam_noise_handle.clone(),
            });
            ent_cmds.with_children(|parent| {
                parent.spawn((
                    CanyonTerrainVisualMarker,
                    Mesh3d(meshes.add(canyon_terrain_mesh)),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::WHITE,
                        perceptual_roughness: plat.roughness,
                        ..default()
                    })),
                    Transform::from_xyz(0.0, offset_y, 0.0),
                ));
            });
            commands.spawn((
                Mesh3d(meshes.add(canyon_river_mesh)),
                MeshMaterial3d(river_mat),
                Transform::IDENTITY,
                Visibility::Visible,
                bevy::light::NotShadowCaster,
            ));
        } else {
            ent_cmds.insert((
                Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(c.0, c.1, c.2),
                    perceptual_roughness: plat.roughness,
                    ..default()
                })),
            ));

            // اگر پلتفرم پایگاه اصلی غرب یا شرق است، حلقه‌های سنگی تزئینی و پرچم‌های تیم را اضافه می‌کنیم
            if plat.elevation_tier == 2 {
                let trim_color = if plat.team == TeamId::Dawn {
                    Color::srgb(0.22, 0.62, 0.52)
                } else {
                    Color::srgb(0.72, 0.24, 0.22)
                };
                let banner_emissive = if plat.team == TeamId::Dawn {
                    LinearRgba::new(0.15, 1.8, 1.2, 1.0)
                } else {
                    LinearRgba::new(2.2, 0.25, 0.15, 1.0)
                };
                ent_cmds.with_children(|parent| {
                    parent.spawn((
                        Mesh3d(meshes.add(Cylinder::new(23.5, 0.18))),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: Color::srgb(0.52, 0.51, 0.48),
                            perceptual_roughness: 0.72,
                            ..default()
                        })),
                        Transform::from_xyz(0.0, size.y * 0.5 + 0.05, 0.0),
                    ));
                    parent.spawn((
                        Mesh3d(meshes.add(Torus::new(18.5, 19.6))),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: trim_color,
                            emissive: banner_emissive * 0.35,
                            perceptual_roughness: 0.45,
                            ..default()
                        })),
                        Transform::from_xyz(0.0, size.y * 0.5 + 0.12, 0.0),
                    ));
                    // ستون‌ها و پرچم‌های بلند پایگاه
                    for &bz in &[-18.0_f32, 18.0_f32] {
                        parent.spawn((
                            Mesh3d(meshes.add(Cuboid::new(0.4, 5.2, 1.6))),
                            MeshMaterial3d(materials.add(StandardMaterial {
                                base_color: trim_color,
                                emissive: banner_emissive,
                                perceptual_roughness: 0.6,
                                ..default()
                            })),
                            Transform::from_xyz(0.0, size.y * 0.5 + 3.2, bz),
                        ));
                    }
                });
            }
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, ent, &plat.id, size.y * 0.5 + 0.8);
    }

    // ۳. رمپ‌ها و پلکان‌های سنگی
    for ramp in &config.map.ramps {
        let size = Vec3::new(ramp.size.0, ramp.size.1, ramp.size.2);
        let c = ramp.color_rgb;
        let mut ent_cmds = commands.spawn((
            ramp_physics_bundle(&config, ramp),
            Visibility::Visible,
        ));
        let ent = ent_cmds.id();
        if custom_glb_exists(&ramp.model_path) {
            ent_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &ramp.model_path,
                    &ramp.model_transform,
                ));
            });
        } else {
            ent_cmds.insert((
                Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(c.0, c.1, c.2),
                    perceptual_roughness: ramp.roughness,
                    ..default()
                })),
            ));
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, ent, &ramp.id, size.y * 0.5 + 0.8);
    }

    // ۴. برکه‌های فیروزه‌ای طبیعی، جویبارهای جنگلی و جریان پویا (River Segments & Lagoons)



    let subdivided_water_mesh = meshes.add(
        Plane3d::default()
            .mesh()
            .size(1.0, 1.0)
            .subdivisions(6),
    );

    for seg in &config.map.river_segments {
        let tf = seg.model_transform.to_transform();
        let pos = tf.translation;
        let size = Vec3::new(
            seg.size.0 * tf.scale.x,
            seg.size.1 * tf.scale.y,
            seg.size.2 * tf.scale.z,
        );
        let c = seg.color_rgb;
        let em = seg.emissive_rgb;
        let flow_n = Vec2::new(seg.flow_dir.0, seg.flow_dir.1).normalize_or_zero();

        let mut ent_cmds = commands.spawn((
            MapObjectId(seg.id.clone()),
            tf,
            Visibility::Visible,
        ));

        let seg_ent = ent_cmds.id();
        if custom_glb_exists(&seg.model_path) {
            ent_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &seg.model_path,
                    &seg.model_transform,
                ));
            });
        } else {
            let water_mat = water_materials.add(WaterSurfaceMaterial {
                uniforms: WaterUniforms {
                    base_color: Vec4::new(c.0, c.1, c.2, 0.80),
                    foam_color: Vec4::new(
                        (c.0 + 0.65 + em.0 * 0.25).min(1.0),
                        (c.1 + 0.45 + em.1 * 0.25).min(1.0),
                        (c.2 + 0.35 + em.2 * 0.25).min(1.0),
                        1.0,
                    ),
                    flow_and_params: Vec4::new(flow_n.x, flow_n.y, 0.0, 0.0),
                    camera_pos: Vec4::new(0.0, 23.0, 17.5, 0.14),
                    player_ripple: Vec4::new(0.0, 0.0, 0.0, -1.0),
                },
                foam_tex: foam_noise_handle.clone(),
            });
            ent_cmds.with_children(|parent| {
                parent.spawn((
                    Mesh3d(subdivided_water_mesh.clone()),
                    MeshMaterial3d(water_mat),
                    Transform::from_xyz(0.0, size.y * 0.5, 0.0)
                        .with_scale(Vec3::new(size.x, 1.0, size.z)),
                ));
            });
        }

        spawn_map_object_label(&mut commands, config.map.show_object_labels, seg_ent, &seg.id, size.y * 0.5 + 0.8);

        if size.x >= 12.0 {
            vfx_queue.0.push(ClientVfxEvent::SpawnPondAmbient {
                pos: pos + Vec3::Y * (size.y * 0.5 + 0.06),
            });
        }

        // نور ملایم فیروزه‌ای روی برکه‌های اصلی و حوضچه مرکزی
        commands.spawn((
            PointLight {
                color: Color::srgb(0.20, 0.88, 0.95),
                intensity: 42_000.0,
                range: size.x.max(size.z) * 0.95,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(pos + Vec3::Y * 1.4),
        ));


    }

    // ۵. آبشارهای طبیعی چندطبقه همراه با ریزش متحرک آب، کف درخشان و مه آبشار
    let _cascade_drop_mesh = meshes.add(Cuboid::new(0.75, 1.1, 0.18));
    let _cascade_drop_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.85, 0.97, 1.0, 0.82),
        emissive: LinearRgba::new(1.1, 2.1, 2.8, 0.82),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    for wf in &config.map.waterfalls {
        let tf = wf.model_transform.to_transform();
        let size = Vec3::new(wf.size.0, wf.size.1, wf.size.2);
        let c = wf.water_color_rgb;
        let em = wf.foam_emissive_rgb;

        let mut ent_cmds = commands.spawn((
            MapObjectId(wf.id.clone()),
            tf,
            Visibility::Visible,
        ));

        if wf.occlusion_fade_enabled {
            ent_cmds.insert(VisionOccludable { is_faded: false, half_extents: size * 0.5 });
        }
        let wf_ent = ent_cmds.id();
        if custom_glb_exists(&wf.model_path) {
            ent_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &wf.model_path,
                    &wf.model_transform,
                ));
            });
        } else {
            let wf_mat = water_materials.add(WaterSurfaceMaterial {
                uniforms: WaterUniforms {
                    base_color: Vec4::new(c.0, c.1, c.2, 0.96),
                    foam_color: Vec4::new(
                        (0.88 + em.0 * 0.12).min(1.0),
                        (0.96 + em.1 * 0.08).min(1.0),
                        1.0,
                        1.0,
                    ),
                    flow_and_params: Vec4::new(0.0, 1.0, 0.0, 1.0),
                    camera_pos: Vec4::new(0.0, 23.0, 17.5, 0.22),
                    player_ripple: Vec4::new(0.0, 0.0, 0.0, -1.0),
                },
                foam_tex: foam_noise_handle.clone(),
            });
            let wf_mesh = meshes.add(build_curved_waterfall_mesh());
            ent_cmds.with_children(|parent| {
                parent.spawn((
                    Mesh3d(wf_mesh),
                    MeshMaterial3d(wf_mat),
                    Transform::from_scale(Vec3::new(size.x, size.y, size.z)),
                    bevy::light::NotShadowCaster,
                ));
            });
        }

        // سیستم ذرات مه در پای هر آبشار
        let mut mist_pos = tf.translation - Vec3::Y * (size.y * 0.45 * tf.scale.y);
        if config.map.canyon.enabled && wf.id == "waterfall_canyon_nw_mouth" {
            mist_pos.y = config.map.canyon.water_y;
        }
        vfx_queue.0.push(ClientVfxEvent::SpawnWaterfallSpray {
            pos: mist_pos + Vec3::Y * 0.35,
        });
        commands.spawn(WaterfallMistEmitter {
            base_pos: mist_pos,
            width: size.x * tf.scale.x,
            timer: Timer::from_seconds(wf.mist_particle_interval_secs.max(0.05), TimerMode::Repeating),
        });
        spawn_map_object_label(&mut commands, config.map.show_object_labels, wf_ent, &wf.id, size.y * 0.5 + 0.8);
    }

    // ۵-ب. نقاط Swing روی دره (قرقره معلق در هوا + طناب + حلقه چشمک‌زن دایره‌ای روی دو لبه پرتگاه)
    if !config.map.swing_points.is_empty() {
        let rope_rgb = config.map.swing_points[0].rope_color_rgb;
        let rope_mesh_handle = meshes.add(Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::MAIN_WORLD | bevy::asset::RenderAssetUsages::RENDER_WORLD,
        ));
        let rope_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(rope_rgb.0, rope_rgb.1, rope_rgb.2),
            perceptual_roughness: 0.92,
            metallic: 0.0,
            ..default()
        });
        commands.spawn((
            SwingRopeVisual {
                mesh_handle: rope_mesh_handle.clone(),
            },
            Mesh3d(rope_mesh_handle),
            MeshMaterial3d(rope_mat),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }

    for sp in &config.map.swing_points {
        let pa = Vec3::new(sp.point_a.0, sp.point_a.1, sp.point_a.2);
        let pb = Vec3::new(sp.point_b.0, sp.point_b.1, sp.point_b.2);
        let pulley_p = Vec3::new(sp.pulley_pos.0, sp.pulley_pos.1, sp.pulley_pos.2);
        let span_dir = Vec3::new(pb.x - pa.x, 0.0, pb.z - pa.z).normalize_or_zero();
        let pulley_rot = if span_dir != Vec3::ZERO {
            Transform::IDENTITY.looking_to(span_dir, Vec3::Y).rotation
        } else {
            Quat::IDENTITY
        };
        let pulley_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(sp.pulley_color_rgb.0, sp.pulley_color_rgb.1, sp.pulley_color_rgb.2),
            metallic: 0.75,
            perceptual_roughness: 0.35,
            ..default()
        });
        let rope_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(sp.rope_color_rgb.0, sp.rope_color_rgb.1, sp.rope_color_rgb.2),
            perceptual_roughness: 0.85,
            ..default()
        });

        let p_ent = commands
            .spawn((
                MapObjectId(sp.id.clone()),
                Transform::from_translation(pulley_p)
                    .with_rotation(pulley_rot)
                    .with_scale(Vec3::splat(sp.pulley_scale)),
                Visibility::Visible,
            ))
            .with_children(|parent| {
                parent.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.45, 0.95, 0.95))),
                    MeshMaterial3d(pulley_mat.clone()),
                    Transform::from_xyz(0.0, 0.15, 0.0),
                ));
                parent.spawn((
                    SwingPulleyWheel { spin_speed: 2.2 },
                    Mesh3d(meshes.add(Cylinder::new(0.55, 0.24))),
                    MeshMaterial3d(pulley_mat.clone()),
                    Transform::IDENTITY.with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ));
                let rope_len = (pulley_p.y - pa.y - 2.2).max(2.0);
                parent.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.045, rope_len))),
                    MeshMaterial3d(rope_mat.clone()),
                    Transform::from_xyz(0.0, -rope_len * 0.5, 0.0),
                ));
            })
            .id();
        spawn_map_object_label(&mut commands, config.map.show_object_labels, p_ent, &sp.id, 1.4);

        for ring_pos in [pa + Vec3::Y * 0.12, pb + Vec3::Y * 0.12, pulley_p] {
            let ring_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(sp.ring_color_rgb.0, sp.ring_color_rgb.1, sp.ring_color_rgb.2, 0.85),
                emissive: LinearRgba::new(sp.ring_emissive_rgb.0, sp.ring_emissive_rgb.1, sp.ring_emissive_rgb.2, 1.0),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            commands.spawn((
                SwingRingIndicator {
                    pulse_speed: sp.ring_pulse_speed,
                    base_scale: sp.ring_radius,
                    emissive_rgb: sp.ring_emissive_rgb,
                    mat_handle: ring_mat.clone(),
                },
                Mesh3d(meshes.add(Torus::new(0.84, 1.0))),
                MeshMaterial3d(ring_mat),
                Transform::from_translation(ring_pos).with_scale(Vec3::splat(sp.ring_radius)),
                NotShadowCaster,
            ));
        }
    }

    // ۶. میدان باستانی دایره‌ای مرکز نقشه (Center Ruined Colosseum Nexus)
    let bridge = &config.map.center_bridge;
    let bc = bridge.color_rgb;
    let ac = bridge.accent_color_rgb;
    let mut bridge_cmds = commands.spawn((
        center_bridge_physics_bundle(&config, bridge),
        Visibility::Visible,
        vfx_client::SnowSurfaceRoot,
    ));
    if bridge.occlusion_fade_enabled {
        bridge_cmds.insert(VisionOccludable {
            is_faded: false,
            half_extents: Vec3::new(bridge.outer_radius, bridge.deck_thickness * 0.5, bridge.outer_radius),
        });
    }

    let bridge_ent = bridge_cmds.id();
    if custom_glb_exists(&bridge.model_path) {
        bridge_cmds.with_children(|parent| {
            parent.spawn(glb_model_bundle(
                &asset_server,
                &bridge.model_path,
                &bridge.model_transform,
            ));
        });
    } else {
        bridge_cmds
            .insert((
                Mesh3d(meshes.add(Cylinder::new(bridge.outer_radius, bridge.deck_thickness))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(bc.0, bc.1, bc.2),
                    perceptual_roughness: bridge.roughness,
                    ..default()
                })),
            ))
            .with_children(|parent| {
                // حلقه‌های سنگی حکاکی‌شده دور حوضچه مرکزی
                parent.spawn((
                    Mesh3d(meshes.add(Torus::new(5.0, 5.8))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::srgb(ac.0, ac.1, ac.2),
                        perceptual_roughness: 0.65,
                        ..default()
                    })),
                    Transform::from_xyz(0.0, bridge.deck_thickness * 0.5 + 0.08, 0.0),
                ));
                parent.spawn((
                    Mesh3d(meshes.add(Torus::new(11.5, 12.2))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: Color::srgb(0.25, 0.72, 0.75),
                        emissive: LinearRgba::new(0.2, 1.4, 1.6, 1.0),
                        perceptual_roughness: 0.35,
                        ..default()
                    })),
                    Transform::from_xyz(0.0, bridge.deck_thickness * 0.5 + 0.04, 0.0),
                ));
            });
    }

    spawn_map_object_label(&mut commands, config.map.show_object_labels, bridge_ent, &bridge.id, bridge.deck_thickness * 0.5 + 1.2);

    // ۶-ب. غار استوانه‌ای نیم‌دایره و سرپوشیده روشان در عریض‌ترین بخش رودخانه
    if config.map.roshan_pit.enabled {
        let pit = &config.map.roshan_pit;
        for pit_bundle in roshan_pit_physics_bundles(&config) {
            commands.spawn(pit_bundle);
        }

        let pit_tf = pit.model_transform.to_transform();

        let mut pit_cmds = commands.spawn((
            RoshanPitVisualRoot,
            pit_tf,
            Visibility::Visible,
        ));
        if pit.occlusion_fade_enabled {
            pit_cmds.insert(VisionOccludable {
                is_faded: false,
                half_extents: Vec3::new(pit.outer_radius, pit.wall_height * 0.6, pit.outer_radius),
            });
        }
        let pit_ent = pit_cmds.id();

        if check_glb_exists("RoshanPit", &pit.model_path) {
            pit_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &pit.model_path,
                    &pit.model_transform,
                ));
            });
        }
        // ۶-ج. مشعل‌ها و نور آتش گرم داخل غار روشان (الهام‌گرفته از نور ارتقای لول)
        let fl = &pit.fire_lights;
        if fl.enabled {
            let base_pos = pit_tf.translation;
            let base_rot = pit_tf.rotation;
            let floor_top_y = base_pos.y + 0.15;
            let fire_col = Color::srgb(fl.light_color_rgb.0, fl.light_color_rgb.1, fl.light_color_rgb.2);
            let bowl_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(
                    fl.brazier_bowl_color_rgb.0,
                    fl.brazier_bowl_color_rgb.1,
                    fl.brazier_bowl_color_rgb.2,
                ),
                metallic: 0.45,
                perceptual_roughness: 0.78,
                ..default()
            });
            let ember_bed_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(fl.flame_core_color_rgb.0, fl.flame_core_color_rgb.1, fl.flame_core_color_rgb.2),
                emissive: LinearRgba::new(
                    fl.flame_emissive_rgb.0 * 0.55,
                    fl.flame_emissive_rgb.1 * 0.42,
                    fl.flame_emissive_rgb.2 * 0.25,
                    1.0,
                ),
                unlit: true,
                ..default()
            });
            let flame_outer_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(fl.light_color_rgb.0, fl.light_color_rgb.1, fl.light_color_rgb.2, 0.88),
                emissive: LinearRgba::new(fl.flame_emissive_rgb.0, fl.flame_emissive_rgb.1, fl.flame_emissive_rgb.2, 1.0),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let flame_core_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(fl.flame_core_color_rgb.0, fl.flame_core_color_rgb.1, fl.flame_core_color_rgb.2, 0.96),
                emissive: LinearRgba::new(
                    fl.flame_emissive_rgb.0 * 1.35,
                    fl.flame_emissive_rgb.1 * 1.35,
                    fl.flame_emissive_rgb.2 * 1.35,
                    1.0,
                ),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });

            let s = fl.brazier_scale;
            let stand_mesh = meshes.add(Cylinder::new(0.24 * s, 0.85 * s));
            let bowl_mesh = meshes.add(Cylinder::new(0.56 * s, 0.28 * s));
            let ember_mesh = meshes.add(Sphere::new(0.42 * s));
            let flame_outer_mesh = meshes.add(Capsule3d::new(0.22 * s, 0.55 * s));
            let flame_core_mesh = meshes.add(Capsule3d::new(0.13 * s, 0.36 * s));

            let ring_r = pit.inner_radius * fl.brazier_radius_ratio;
            for (idx, deg) in fl.brazier_angles_deg.iter().enumerate() {
                let rad = deg.to_radians();
                let horiz = base_rot * Vec3::new(rad.cos() * ring_r, 0.0, rad.sin() * ring_r);
                let brazier_pos = Vec3::new(base_pos.x + horiz.x, floor_top_y, base_pos.z + horiz.z);
                let phase = (idx as f32) * 2.17;

                commands
                    .spawn((
                        Transform::from_translation(brazier_pos),
                        Visibility::Visible,
                    ))
                    .with_children(|brazier| {
                        // پایه سنگی/آهنی آتشدان
                        brazier.spawn((
                            Mesh3d(stand_mesh.clone()),
                            MeshMaterial3d(bowl_mat.clone()),
                            Transform::from_xyz(0.0, 0.42 * s, 0.0),
                            NotShadowCaster,
                        ));
                        // کاسه آتشدان
                        brazier.spawn((
                            Mesh3d(bowl_mesh.clone()),
                            MeshMaterial3d(bowl_mat.clone()),
                            Transform::from_xyz(0.0, 0.92 * s, 0.0),
                            NotShadowCaster,
                        ));
                        // بستر اخگر درخشان داخل آتشدان
                        brazier.spawn((
                            Mesh3d(ember_mesh.clone()),
                            MeshMaterial3d(ember_bed_mat.clone()),
                            Transform::from_xyz(0.0, 1.05 * s, 0.0).with_scale(Vec3::new(1.0, 0.35, 1.0)),
                            NotShadowCaster,
                        ));
                        // شعله بیرونی متحرک
                        brazier.spawn((
                            RoshanPitFireFlame {
                                base_scale: Vec3::new(1.0, 1.25, 1.0),
                                phase,
                            },
                            Mesh3d(flame_outer_mesh.clone()),
                            MeshMaterial3d(flame_outer_mat.clone()),
                            Transform::from_xyz(0.0, 1.38 * s, 0.0).with_scale(Vec3::new(1.0, 1.25, 1.0)),
                            NotShadowCaster,
                        ));
                        // هسته روشن شعله
                        brazier.spawn((
                            RoshanPitFireFlame {
                                base_scale: Vec3::new(0.95, 1.1, 0.95),
                                phase: phase + 1.35,
                            },
                            Mesh3d(flame_core_mesh.clone()),
                            MeshMaterial3d(flame_core_mat.clone()),
                            Transform::from_xyz(0.0, 1.28 * s, 0.0).with_scale(Vec3::new(0.95, 1.1, 0.95)),
                            NotShadowCaster,
                        ));
                        // نور نقطه‌ای گرم و لرزان آتش
                        brazier.spawn((
                            RoshanPitFireLight {
                                base_intensity: fl.light_intensity,
                                phase,
                            },
                            PointLight {
                                color: fire_col,
                                intensity: fl.light_intensity,
                                range: fl.light_range,
                                shadow_maps_enabled: false,
                                ..default()
                            },
                            Transform::from_xyz(0.0, fl.brazier_height, 0.0),
                        ));
                    });
            }

            // نور گرم مرکزی در سقف داخلی غار برای روشنایی یکنواخت محیط و روشان
            if fl.center_fill_intensity > 0.0 {
                commands.spawn((
                    RoshanPitFireLight {
                        base_intensity: fl.center_fill_intensity,
                        phase: 0.75,
                    },
                    PointLight {
                        color: fire_col,
                        intensity: fl.center_fill_intensity,
                        range: fl.center_fill_range,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(base_pos.x, floor_top_y + fl.center_fill_height, base_pos.z),
                ));
            }
        }

        spawn_map_object_label(
            &mut commands,
            config.map.show_object_labels,
            pit_ent,
            &pit.id,
            pit.wall_height + 1.5,
        );
    }

    // ۷. مسیرهای سنگ‌فرش ۳ لاین اصلی (Top, Mid, Bot) + مدل GLB اختصاصی فقط برای پله‌های ورودی دو پایگاه
    for lane in &config.map.lanes {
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
            let a = lane.waypoints[seg_idx];
            let b = lane.waypoints[seg_idx + 1];
            let start = Vec3::new(a.0, a.1, a.2);
            let end = Vec3::new(b.0, b.1, b.2);
            let len_3d = start.distance(end);
            if len_3d <= 0.1 {
                continue;
            }

            let entrance_stair_opt = if seg_idx == 0 {
                Some(&lane.dawn_entrance_stair)
            } else if seg_idx == last_seg_idx {
                Some(&lane.dusk_entrance_stair)
            } else {
                None
            };

            if let Some(stair) = entrance_stair_opt {
                // کلیدر منشور مثلثی توپر اسپاون می‌شود تا زیر پله خالی نباشد (بدون مش Bevy و بدون جدول کناری)
                commands.spawn(entrance_stair_physics_bundle(
                    &config,
                    format!("{}_seg_{}", lane.id, seg_idx),
                    start,
                    end,
                    lane.width,
                ));

                assert!(
                    custom_glb_exists(&stair.model_path),
                    "خطای بحرانی: فایل مدل پله '{}' در مسیر assets/ یافت نشد!",
                    stair.model_path
                );

                let scene_handle = asset_server.load(format!("{}#Scene0", stair.model_path));
                let mut stair_cmds = commands.spawn((
                    WorldAssetRoot(scene_handle),
                    model_transform_to_bevy(&stair.model_transform),
                    Visibility::Visible,
                    vfx_client::SnowSurfaceRoot,
                ));
                if stair.occlusion_fade_enabled {
                    stair_cmds.insert(VisionOccludable {
                        is_faded: false,
                        half_extents: Vec3::new(
                            lane.width * 0.5,
                            (start.y - end.y).abs() * 0.5 + lane.thickness * 0.5,
                            len_3d * 0.5,
                        ),
                    });
                }
            } else {
                // سایر سگمنت‌های لاین (از جمله پل میانی) همچنان با طراحی فعلی Bevy رندر می‌شوند
                let mut seg_cmds = commands.spawn((
                    vfx_client::SnowSurfaceRoot,
                    Mesh3d(meshes.add(Cuboid::new(lane.width, lane.thickness, len_3d))),
                    MeshMaterial3d(lane_mat.clone()),
                    lane_segment_physics_bundle(
                        &config,
                        format!("{}_seg_{}", lane.id, seg_idx),
                        start,
                        end,
                        lane.width,
                        lane.thickness,
                    ),
                    Visibility::Visible,
                ));
                if lane.occlusion_fade_enabled {
                    seg_cmds.insert(VisionOccludable {
                        is_faded: false,
                        half_extents: Vec3::new(lane.width * 0.5, lane.thickness * 0.5, len_3d * 0.5),
                    });
                }
                seg_cmds.with_children(|parent| {
                    // لبه‌های سنگی دو طرف جاده (Curbs)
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

    // ۸. چشمه‌های مقدس پایگاه‌ها (Fountains)
    for ftn in &config.map.fountains {
        let mut tf = ftn.model_transform.to_transform();
        tf.translation.y += ftn.rim_height * 0.5 * tf.scale.y;
        let mut ftn_cmds = commands.spawn((
            MapObjectId(ftn.id.clone()),
            tf,
            Visibility::Visible,
            vfx_client::SnowSurfaceRoot,
        ));
        let ftn_ent = ftn_cmds.id();
        if check_glb_exists("Fountain", &ftn.model_path) {
            ftn_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &ftn.model_path,
                    &ftn.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, ftn_ent, &ftn.id, ftn.rim_height * 0.5 + 1.0);
    }

    // ۹. کریستال‌های باستانی هر دو تیم (Ancients: زمردی در غرب، یاقوتی در شرق)
    for (anc_idx, anc) in config.map.ancients.iter().enumerate() {
        let bs = Vec3::new(anc.base_size.0, anc.base_size.1, anc.base_size.2);

        let mut anc_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            ancient_physics_bundle(&config, anc_idx, anc),
            AncientVisualRoot {
                index: anc_idx,
                is_dead: false,
                is_highlighted: false,
            },
            Visibility::Visible,
        ));

        if anc.occlusion_fade_enabled {
            anc_cmds.insert(VisionOccludable { is_faded: false, half_extents: Vec3::new(bs.x * 0.5, anc.core_height * 0.6, bs.z * 0.5) });
        }
        let anc_ent = anc_cmds.id();
        if check_glb_exists("Ancient", &anc.model_path) {
            anc_cmds.with_children(|parent| {
                let mut glb = glb_model_bundle(
                    &asset_server,
                    &anc.model_path,
                    &anc.model_transform,
                );
                glb.1.translation.y = -anc.core_height * 0.5;
                parent.spawn(glb);
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, anc_ent, &anc.id, anc.base_size.1 * 0.5 + anc.core_height + 1.0);
    }

    // ۱۰. ۱۸ برج دفاعی (Turrets) در هر ۳ لاین مطابق تصویر مرجع
    for (t_idx, tur) in config.map.turrets.iter().enumerate() {
        let mut tur_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            turret_physics_bundle(&config, t_idx, tur),
            TurretVisualRoot {
                index: t_idx,
                is_dead: false,
                is_highlighted: false,
            },
            Visibility::Visible,
        ));

        if tur.occlusion_fade_enabled {
            tur_cmds.insert(VisionOccludable { is_faded: false, half_extents: Vec3::new(tur.base_radius * 1.4, tur.height * 0.55, tur.base_radius * 1.4) });
        }
        let tur_ent = tur_cmds.id();
        if check_glb_exists("Turret", &tur.model_path) {
            tur_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &tur.model_path,
                    &tur.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, tur_ent, &tur.id, tur.height * 0.5 + tur.head_radius * 2.0 + 1.0);
    }

    // ۱۰-ب. ۱۲ باراکس (۲ ساختمان پشت هر تاور Tier 3 در هر لاین)
    for (b_idx, bar) in config.map.barracks.iter().enumerate() {
        let bs = Vec3::new(bar.size.0, bar.size.1, bar.size.2);
        let mut bar_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            barracks_physics_bundle(&config, b_idx, bar),
            BarracksVisualRoot {
                index: b_idx,
                is_dead: false,
                is_highlighted: false,
            },
            Visibility::Visible,
        ));
        if bar.occlusion_fade_enabled {
            bar_cmds.insert(VisionOccludable {
                is_faded: false,
                half_extents: bs * 0.5,
            });
        }
        let bar_ent = bar_cmds.id();
        if check_glb_exists("Barracks", &bar.model_path) {
            bar_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &bar.model_path,
                    &bar.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, bar_ent, &bar.id, bs.y * 0.5 + 1.2);
    }

    // ۱۱. کوه‌ها، صخره‌های چندلایه خزه‌دار و باروهای سنگی دور نقشه
    for mtn in &config.map.mountains {
        let size = Vec3::new(mtn.size.0, mtn.size.1, mtn.size.2);
        let mut mtn_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            mountain_physics_bundle(&config, mtn),
            Visibility::Visible,
            MountainVisualMarker {
                shadows_optimized: false,
            },
        ));

        if mtn.occlusion_fade_enabled {
            mtn_cmds.insert(VisionOccludable { is_faded: false, half_extents: size * 0.5 });
        }
        let mtn_ent = mtn_cmds.id();
        if check_glb_exists("Mountain", &mtn.model_path) {
            mtn_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &mtn.model_path,
                    &mtn.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, mtn_ent, &mtn.id, size.y * 0.5 + 1.5);
    }

    // ۱۲. جنگل انبوه درختان کاج چندطبقه (۸۸ درخت در سراسر برکه‌ها و مسیرهای جنگلی)
    for tree in &config.map.trees {
        let mut tree_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            tree_physics_bundle(&config, tree),
            Visibility::Visible,
        ));

        if tree.occlusion_fade_enabled {
            tree_cmds.insert(VisionOccludable { is_faded: false, half_extents: Vec3::new(tree.canopy_radius, (tree.trunk_height + tree.canopy_height) * 0.5, tree.canopy_radius) });
        }
        tree_cmds.insert(TreeVisualMarker { shadows_optimized: false });
        let tree_ent = tree_cmds.id();
        if check_glb_exists("Tree", &tree.model_path) {
            tree_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &tree.model_path,
                    &tree.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, tree_ent, &tree.id, tree.trunk_height * 0.5 + tree.canopy_height + 0.8);
    }

    // ۱۳. خرابه‌های باستانی، دیوارهای شکسته و سنگرهای تاکتیکی (Obstacles)
    for obs in &config.obstacles {
        let size = Vec3::new(obs.size.0, obs.size.1, obs.size.2);
        let mut obs_cmds = commands.spawn((
            vfx_client::SnowSurfaceRoot,
            obstacle_physics_bundle(&config, obs),
            Visibility::Visible,
        ));

        if obs.occlusion_fade_enabled {
            obs_cmds.insert(VisionOccludable { is_faded: false, half_extents: size * 0.5 });
        }
        let obs_ent = obs_cmds.id();
        if check_glb_exists("Obstacle", &obs.model_path) {
            obs_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &obs.model_path,
                    &obs.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, obs_ent, &obs.id, size.y * 0.5 + 0.8);
    }

    // ۱۴. اهداف تیراندازی
    for (index, t) in config.targets.iter().enumerate() {
        let pos = t.model_transform.location_vec();
        let size = Vec3::new(t.size.0, t.size.1, t.size.2);
        let color = Color::srgb(t.color_rgb.0, t.color_rgb.1, t.color_rgb.2);
        let mut target_cmds = commands.spawn((
            Visibility::Visible,
            VisualTarget {
                index,
                max_hp: t.max_hp,
                hp: t.max_hp,
                hit_flash_timer: 0.0,
                base_pos: pos,
                base_scale: t.model_transform.scale_vec(),
                base_color: color,
                is_dead: false,
                is_server_visible: true,
            },
            target_physics_bundle(&config, index, t),
        ));

        let target_ent = target_cmds.id();
        if check_glb_exists("Target", &t.model_path) {
            target_cmds.with_children(|parent| {
                parent.spawn(glb_model_bundle(
                    &asset_server,
                    &t.model_path,
                    &t.model_transform,
                ));
            });
        }
        spawn_map_object_label(&mut commands, config.map.show_object_labels, target_ent, &t.id, size.y * 0.5 + 0.8);
    }

    // ۱۴-ب. برچسب موقعیت کمپ‌های جنگل (برای طراحی دقیق مپ هنگام فعال بودن show_object_labels)
    if config.map.show_object_labels {
        for camp in &config.neutral_camps.camps {
            let camp_ent = commands
                .spawn((
                    Transform::from_xyz(camp.center.0, camp.center.1, camp.center.2),
                    GlobalTransform::default(),
                ))
                .id();
            spawn_map_object_label(
                &mut commands,
                config.map.show_object_labels,
                camp_ent,
                &camp.id,
                1.8,
            );
        }
    }

    // ۱۵. ذرات معلق جادویی و شب‌تاب‌های درخشان بالای برکه‌ها و جنگل (Ambient VFX Motes)
    let firefly_mesh = meshes.add(Sphere::new(0.09));
    let cyan_mote_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 1.0, 0.9),
        emissive: LinearRgba::new(1.5, 6.5, 5.5, 1.0),
        unlit: true,
        ..default()
    });
    let gold_mote_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.9, 0.4),
        emissive: LinearRgba::new(5.5, 4.2, 0.8, 1.0),
        unlit: true,
        ..default()
    });

    for i in 0..36 {
        let angle = (i as f32) * 0.52;
        let r = 12.0 + ((i % 7) as f32) * 11.5;
        let base = Vec3::new(
            angle.cos() * r * 1.15,
            1.4 + ((i % 4) as f32) * 0.65,
            angle.sin() * r * 0.78,
        );
        commands.spawn((
            Mesh3d(firefly_mesh.clone()),
            MeshMaterial3d(if i % 2 == 0 {
                cyan_mote_mat.clone()
            } else {
                gold_mote_mat.clone()
            }),
            Transform::from_translation(base),
            AmbientFloatingMote {
                base_pos: base,
                drift_amp: Vec3::new(1.2, 0.55, 1.2),
                freq: 1.1 + (i % 5) as f32 * 0.22,
                phase: i as f32 * 0.7,
            },
        ));
    }

    // ۱۶. ساخت سیستم Fog of War (مه جنگ Dota 2 با برتری ارتفاع و موانع دید)
    let fow_state = init_fog_of_war(&config, &mut images);
    let fog_handle = fow_state.fog_image.clone();
    commands.spawn((
        Mesh3d(
            meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(config.map.map_dimensions.0, config.map.map_dimensions.1),
            ),
        ),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(fog_handle.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })),
        Transform::from_xyz(0.0, 2.52, 0.0),
    ));
    commands.insert_resource(fow_state);

    // ۱۷. ساخت تکسچر دقیق مینی‌مپ از تمام مسیرها و آبجکت‌های نقشه و نمایش آن در پایین سمت راست
    let minimap_image = bake_minimap_image(&config);
    let minimap_handle = images.add(minimap_image);
    spawn_minimap_ui(&mut commands, &config, minimap_handle, fog_handle);
    spawn_hero_hud_ui(&mut commands);
    spawn_top_match_hud_ui(&mut commands);
    spawn_hero_kill_feed_ui(&mut commands);
    spawn_scoreboard_ui(&mut commands, &config);
    spawn_death_screen_overlay(&mut commands);
    spawn_end_of_match_overlay(&mut commands);
    spawn_chat_ui(&mut commands);
    spawn_pause_overlay_ui(&mut commands);
    spawn_telemetry_hud_ui(&mut commands);
    spawn_ingame_exit_button_ui(&mut commands);
    spawn_spectator_hud_ui(&mut commands, &config);
    spawn_match_overlay_ui(&mut commands, &config, &asset_server);

    let shared_fx = SharedFxAssets {
        bullet_mesh: meshes.add(Cone {
            radius: 0.028,
            height: 0.42,
        }),
        bullet_mat: materials.add(StandardMaterial::default()),
        muzzle_flash_mesh: meshes.add(Cone {
            radius: 0.07,
            height: 0.28,
        }),
        muzzle_flash_mat: materials.add(StandardMaterial::default()),
        shell_mesh: meshes.add(Cylinder::new(
            config.physics.shell_collider_radius,
            config.physics.shell_collider_half_height * 2.0,
        )),
        shell_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.78, 0.25),
            metallic: 0.9,
            perceptual_roughness: 0.25,
            ..default()
        }),
        dust_mesh: meshes.add(Cuboid::new(0.08, 0.08, 0.08)),
        dust_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.55, 0.5, 0.45),
            ..default()
        }),
        water_droplet_mesh: meshes.add(Sphere::new(0.045)),
        water_droplet_mat: materials.add(StandardMaterial {
            base_color: Color::srgba(0.75, 0.88, 0.92, 0.55),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.15,
            ..default()
        }),
        level_up_pillar_mesh: meshes.add(Cylinder::new(0.85, 6.8)),
        level_up_ring_mesh: meshes.add(Torus::new(0.95, 1.15)),
        level_up_spark_mesh: meshes.add(Sphere::new(0.06)),
        level_up_pillar_mat: materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.86, 0.25, 0.42),
            emissive: LinearRgba::new(6.5, 4.8, 0.8, 0.42),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        }),
        level_up_spark_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.90, 0.35),
            emissive: LinearRgba::new(10.0, 7.2, 1.2, 1.0),
            unlit: true,
            ..default()
        }),
        coin_mesh: meshes.add(Cylinder::new(0.11, 0.03)),
        coin_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.84, 0.16),
            emissive: LinearRgba::new(5.5, 4.0, 0.4, 1.0),
            metallic: 0.85,
            perceptual_roughness: 0.25,
            ..default()
        }),
        grenade_mesh: meshes.add(Sphere::new(config.physics.grenade_collider_radius)),
        grenade_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.38, 0.18),
            metallic: 0.6,
            perceptual_roughness: 0.4,
            ..default()
        }),
        grenade_led_mesh: meshes.add(Sphere::new(config.physics.grenade_collider_radius * 0.45)),
        creep_rifle_parts: vec![
            (meshes.add(Cuboid::new(0.055, 0.10, 0.44)), Transform::from_xyz(0.0, 0.03, -0.12), false),
            (meshes.add(Cuboid::new(0.048, 0.075, 0.30)), Transform::from_xyz(0.0, 0.035, -0.42), true),
            (meshes.add(Cylinder::new(0.013, 0.40)), Transform::from_xyz(0.0, 0.045, -0.60).with_rotation(Quat::from_rotation_x(PI * 0.5)), false),
            (meshes.add(Cylinder::new(0.019, 0.07)), Transform::from_xyz(0.0, 0.045, -0.80).with_rotation(Quat::from_rotation_x(PI * 0.5)), true),
            (meshes.add(Cuboid::new(0.048, 0.085, 0.22)), Transform::from_xyz(0.0, 0.02, 0.18), true),
            (meshes.add(Cuboid::new(0.04, 0.19, 0.072)), Transform::from_xyz(0.0, -0.09, -0.24).with_rotation(Quat::from_rotation_x(0.22)), true),
            (meshes.add(Cuboid::new(0.042, 0.13, 0.055)), Transform::from_xyz(0.0, -0.05, -0.02).with_rotation(Quat::from_rotation_x(-0.25)), false),
            (meshes.add(Cuboid::new(0.044, 0.05, 0.10)), Transform::from_xyz(0.0, 0.10, -0.14), true),
        ],
        creep_rifle_body_dawn: materials.add(StandardMaterial {
            base_color: Color::srgb(0.14, 0.16, 0.19),
            metallic: 0.85,
            perceptual_roughness: 0.35,
            ..default()
        }),
        creep_rifle_accent_dawn: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.72, 0.58),
            metallic: 0.65,
            perceptual_roughness: 0.42,
            ..default()
        }),
        creep_rifle_body_dusk: materials.add(StandardMaterial {
            base_color: Color::srgb(0.17, 0.14, 0.16),
            metallic: 0.85,
            perceptual_roughness: 0.35,
            ..default()
        }),
        creep_rifle_accent_dusk: materials.add(StandardMaterial {
            base_color: Color::srgb(0.86, 0.28, 0.22),
            metallic: 0.65,
            perceptual_roughness: 0.42,
            ..default()
        }),
        creep_rifle_body_neutral: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.15, 0.12),
            metallic: 0.85,
            perceptual_roughness: 0.35,
            ..default()
        }),
        creep_rifle_accent_neutral: materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.62, 0.18),
            metallic: 0.65,
            perceptual_roughness: 0.42,
            ..default()
        }),
    };
    commands.insert_resource(shared_fx);
    spawn_laser_and_reticle_visuals(
        &mut commands,
        &config,
        &mut meshes,
        &mut materials,
    );

    let gltf_handle = asset_server.load(&config.animations.model_path);
    commands.insert_resource(SoldierGltfHandle {
        model_path: config.animations.model_path.clone(),
        handle: gltf_handle,
    });
    let mut creep_anim_cache = CreepModelAnimCache::default();
    creep_anim_cache.register(
        "lane_dawn",
        &config.creeps.dawn_model_path,
        &config.creeps.anim_run,
        &config.creeps.anim_idle,
        &config.creeps.anim_fire,
        None,
        &config.creeps.anim_die,
        &asset_server,
    );
    creep_anim_cache.register(
        "lane_dusk",
        &config.creeps.dusk_model_path,
        &config.creeps.anim_run,
        &config.creeps.anim_idle,
        &config.creeps.anim_fire,
        None,
        &config.creeps.anim_die,
        &asset_server,
    );
    let roshan_dragon_tid = config.neutral_camps.roshan_dragon.creep_type_id.as_str();
    let roshan_roar_anim = config.neutral_camps.roshan_dragon.anim_roar.as_str();
    for (tid, ct) in &config.neutral_camps.creep_types {
        let roar_opt = if tid == roshan_dragon_tid {
            Some(roshan_roar_anim)
        } else {
            None
        };
        creep_anim_cache.register(
            tid,
            &ct.model_path,
            &ct.anim_run,
            &ct.anim_idle,
            &ct.anim_fire,
            roar_opt,
            &ct.anim_die,
            &asset_server,
        );
    }
    commands.insert_resource(creep_anim_cache);
    let dawn_tur_path = config
        .map
        .turrets
        .iter()
        .find(|t| t.team == TeamId::Dawn)
        .map(|t| t.model_path.clone())
        .unwrap_or_else(|| config.creeps.dawn_model_path.clone());
    let dusk_tur_path = config
        .map
        .turrets
        .iter()
        .find(|t| t.team == TeamId::Dusk)
        .map(|t| t.model_path.clone())
        .unwrap_or_else(|| dawn_tur_path.clone());
    commands.insert_resource(TurretGltfHandles {
        dawn: asset_server.load(&dawn_tur_path),
        dusk: asset_server.load(&dusk_tur_path),
    });
}

// -----------------------------------------------------------------------------
// سیستم پویایی محیط، جریان آب، آبشارها، حلقه‌های موج آب و تعامل ورود بازیکن به آب
// -----------------------------------------------------------------------------


fn update_swing_rope_visual_system(
    time: Res<Time>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    weapon_status: Res<WeaponAttachmentStatus>,
    global_tfs: Query<&GlobalTransform>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut rope_q: Query<(&SwingRopeVisual, &mut Visibility)>,
) {
    let Ok((rope, mut vis)) = rope_q.single_mut() else {
        return;
    };
    if !match_flow.is_in_game()
        || !render_state.traversal_active
        || render_state.traversal_anim_name != "start_swing"
    {
        *vis = Visibility::Hidden;
        return;
    }
    let Some(pulley_pos) = render_state.swing_pulley_pos else {
        *vis = Visibility::Hidden;
        return;
    };

    let hand_pos = weapon_status
        .hand_entity
        .and_then(|e| global_tfs.get(e).ok())
        .map(|gt| gt.translation())
        .unwrap_or_else(|| {
            let fwd = render_state.soldier_facing_dir.normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            render_state.soldier_pos + Vec3::Y * 1.42 + fwd * 0.32 + right * 0.22
        });

    let throw_t = render_state.swing_throw_progress.clamp(0.0, 1.0);
    if throw_t <= 0.01 {
        *vis = Visibility::Hidden;
        return;
    }

    let tip_pos = hand_pos.lerp(pulley_pos, throw_t);
    let chord = tip_pos - hand_pos;
    let chord_len = chord.length();
    if chord_len < 0.05 {
        *vis = Visibility::Hidden;
        return;
    }
    let dir = chord / chord_len;
    let mut side = dir.cross(Vec3::Y).normalize_or_zero();
    if side == Vec3::ZERO {
        side = Vec3::X;
    }
    let up_perp = side.cross(dir).normalize_or_zero();
    let t_sec = time.elapsed_secs();

    const SEGMENTS: usize = 18;
    const SIDES: usize = 6;
    let rope_radius = 0.042_f32;

    let mut spine = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let u = i as f32 / SEGMENTS as f32;
        let base = hand_pos.lerp(tip_pos, u);
        let env = (u * std::f32::consts::PI).sin();

        let offset = if throw_t < 0.999 {
            let whip_amp = (1.0 - throw_t * 0.65) * 0.55 * env;
            let wave = (u * 9.0 - t_sec * 20.0).sin();
            let lift = (1.0 - throw_t) * 0.35 * env;
            side * (whip_amp * wave) + up_perp * lift
        } else {
            let sag = 4.0 * u * (1.0 - u) * 0.52;
            let sway = 0.09 * env * (t_sec * 5.2 + u * 3.0).sin();
            Vec3::new(0.0, -sag, 0.0) + side * sway
        };
        spine.push(base + offset);
    }

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity((SEGMENTS + 1) * SIDES);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity((SEGMENTS + 1) * SIDES);
    let mut indices: Vec<u32> = Vec::with_capacity(SEGMENTS * SIDES * 6);

    for (i, &p) in spine.iter().enumerate() {
        let tangent = if i == 0 {
            (spine[1] - spine[0]).normalize_or_zero()
        } else if i == SEGMENTS {
            (spine[SEGMENTS] - spine[SEGMENTS - 1]).normalize_or_zero()
        } else {
            (spine[i + 1] - spine[i - 1]).normalize_or_zero()
        };
        let t_dir = if tangent == Vec3::ZERO { dir } else { tangent };
        let mut n1 = t_dir.cross(Vec3::Y).normalize_or_zero();
        if n1 == Vec3::ZERO {
            n1 = Vec3::X;
        }
        let n2 = n1.cross(t_dir).normalize_or_zero();
        for s in 0..SIDES {
            let ang = (s as f32 / SIDES as f32) * std::f32::consts::TAU;
            let norm = (n1 * ang.cos() + n2 * ang.sin()).normalize_or_zero();
            let vtx = p + norm * rope_radius;
            positions.push([vtx.x, vtx.y, vtx.z]);
            normals.push([norm.x, norm.y, norm.z]);
        }
    }

    for i in 0..SEGMENTS {
        let row_a = (i * SIDES) as u32;
        let row_b = ((i + 1) * SIDES) as u32;
        for s in 0..SIDES {
            let s_next = ((s + 1) % SIDES) as u32;
            let s_u32 = s as u32;
            indices.push(row_a + s_u32);
            indices.push(row_b + s_u32);
            indices.push(row_b + s_next);

            indices.push(row_a + s_u32);
            indices.push(row_b + s_next);
            indices.push(row_a + s_next);
        }
    }

    if let Some(mut mesh) = meshes.get_mut(&rope.mesh_handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_indices(bevy::mesh::Indices::U32(indices));
    }
    *vis = Visibility::Visible;
}


fn sync_toxic_pools_visual_system(
    mut commands: Commands,
    time: Res<Time>,
    match_flow: Res<ClientMatchFlow>,
    mut render_state: ResMut<ClientRenderState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut toxic_materials: ResMut<Assets<ToxicPoolMaterial>>,
    mut pool_q: Query<(Entity, &mut ToxicPoolVisual, &mut Transform)>,
    mut bubble_q: Query<(Entity, &mut ToxicBubbleParticle, &mut Transform), Without<ToxicPoolVisual>>,
) {
    let dt = time.delta_secs();
    let t_secs = time.elapsed_secs();

    for (ent, mut b, mut tf) in &mut bubble_q {
        b.timer.tick(time.delta());
        if b.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        tf.translation += b.vel * dt;
        let rem = 1.0 - b.timer.fraction();
        tf.scale = Vec3::splat(rem.max(0.15));
    }

    if !match_flow.is_in_game() {
        for (ent, _, _) in &pool_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let mut existing_ids = Vec::new();
    for (ent, mut pool_vis, mut tf) in &mut pool_q {
        if let Some(snap) = render_state.toxic_pools.iter().find(|p| p.id == pool_vis.id).cloned() {
            existing_ids.push(pool_vis.id);
            let frac = (snap.remaining_secs / snap.total_duration.max(0.1)).clamp(0.0, 1.0);
            let pulse = 0.94 + 0.06 * (t_secs * 5.5 + snap.id as f32).sin();
            tf.translation = snap.pos + Vec3::Y * 0.06;
            tf.scale = Vec3::new(snap.radius * pulse, 1.0, snap.radius * pulse);
            if let Some(mut mat) = toxic_materials.get_mut(&pool_vis.mat_handle) {
                mat.uniforms.params.x = t_secs;
                mat.uniforms.params.y = frac;
            }
            pool_vis.bubble_timer -= dt;
            if pool_vis.bubble_timer <= 0.0 {
                pool_vis.bubble_timer = 0.14;
                let ang = render_state.next_fx_rand() * std::f32::consts::TAU;
                let r = render_state.next_fx_rand().sqrt() * snap.radius * 0.85;
                let bx = snap.pos.x + ang.cos() * r;
                let bz = snap.pos.z + ang.sin() * r;
                let b_mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(0.45, 1.0, 0.25, 0.82),
                    emissive: LinearRgba::new(0.8, 5.2, 0.7, 1.0),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                commands.spawn((
                    ToxicBubbleParticle {
                        vel: Vec3::new(0.0, 1.25 + render_state.next_fx_rand() * 0.9, 0.0),
                        timer: Timer::from_seconds(0.65, TimerMode::Once),
                    },
                    Mesh3d(meshes.add(Sphere::new(0.14))),
                    MeshMaterial3d(b_mat),
                    Transform::from_xyz(bx, snap.pos.y + 0.12, bz),
                    NotShadowCaster,
                ));
            }
        } else {
            safe_despawn(&mut commands, ent);
        }
    }

    for snap in &render_state.toxic_pools {
        if !existing_ids.contains(&snap.id) {
            let mat_handle = toxic_materials.add(ToxicPoolMaterial {
                uniforms: ToxicPoolUniforms {
                    core_color: Vec4::new(0.10, 0.72, 0.14, 1.0),
                    edge_color: Vec4::new(0.42, 1.0, 0.22, 1.0),
                    params: Vec4::new(t_secs, 1.0, (snap.id as f32) * 0.73, 2.4),
                },
            });
            commands.spawn((
                ToxicPoolVisual {
                    id: snap.id,
                    mat_handle: mat_handle.clone(),
                    bubble_timer: 0.05,
                },
                Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
                MeshMaterial3d(mat_handle),
                Transform::from_translation(snap.pos + Vec3::Y * 0.06)
                    .with_scale(Vec3::new(snap.radius, 1.0, snap.radius)),
                NotShadowCaster,
            ));
        }
    }
}


#[allow(clippy::too_many_arguments)]
#[derive(Component)]
enum GrenadeZoneVisualHandle {
    Smoke(Handle<SmokeCloudMaterial>),
    Fire(Handle<FireZoneMaterial>),
    Vision(Handle<VisionZoneMaterial>),
    GravityVortex(Handle<VortexZoneMaterial>),
    TectonicWall(Handle<TectonicWallMaterial>),
    BioNano(Handle<BioNanoZoneMaterial>),
}

#[derive(Component)]
struct GrenadeZoneVisual {
    id: u64,
    kind: GrenadeZoneKind,
}

#[derive(SystemParam)]
struct GrenadeZoneMaterials<'w> {
    smoke_mats: ResMut<'w, Assets<SmokeCloudMaterial>>,
    fire_mats: ResMut<'w, Assets<FireZoneMaterial>>,
    vision_mats: ResMut<'w, Assets<VisionZoneMaterial>>,
    vortex_mats: ResMut<'w, Assets<VortexZoneMaterial>>,
    wall_mats: ResMut<'w, Assets<TectonicWallMaterial>>,
    bionano_mats: ResMut<'w, Assets<BioNanoZoneMaterial>>,
}

/// ساخت مش سه‌بعدی نیم‌کره (Hemisphere) برای ابر دود که دقیقاً از کف زمین (y = 0) تا قله (y = 1) قوس می‌زند
fn build_smoke_hemisphere_mesh(sectors: u32, stacks: u32) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for st in 0..=stacks {
        let v = st as f32 / stacks as f32;
        // زاویه ارتفاعی از 0 (کف زمین) تا PI/2 (قله نیم‌کره)
        let phi = v * std::f32::consts::FRAC_PI_2;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        for se in 0..=sectors {
            let u = se as f32 / sectors as f32;
            let theta = u * std::f32::consts::TAU;
            let nx = cos_p * theta.cos();
            let ny = sin_p;
            let nz = cos_p * theta.sin();
            positions.push([nx, ny, nz]);
            normals.push([nx, ny, nz]);
            uvs.push([u, v]);
        }
    }

    let stride = sectors + 1;
    for st in 0..stacks {
        for se in 0..sectors {
            let i0 = st * stride + se;
            let i1 = i0 + 1;
            let i2 = (st + 1) * stride + se;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }

    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::MAIN_WORLD | bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(bevy::mesh::Indices::U32(indices));
    mesh
}

#[allow(clippy::too_many_arguments)]
fn sync_grenade_zones_visual_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut zone_mats: GrenadeZoneMaterials,
    mut zone_q: Query<(Entity, &GrenadeZoneVisual, &GrenadeZoneVisualHandle, &mut Transform)>,
) {
    let t_secs = time.elapsed_secs();
    if !match_flow.is_in_game() {
        for (ent, _, _, _) in &zone_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let ge = &config.fx.grenade_explosion_vfx;
    let mut existing_ids = Vec::new();
    for (ent, zvis, handle, mut tf) in &mut zone_q {
        if let Some(snap) = render_state.grenade_zones.iter().find(|z| z.id == zvis.id && z.kind == zvis.kind) {
            existing_ids.push(zvis.id);
            let frac = (snap.remaining_secs / snap.total_duration.max(0.1)).clamp(0.0, 1.0);
            match handle {
                GrenadeZoneVisualHandle::Smoke(mat_h) => {
                    let expand = (1.0 - (1.0 - (snap.total_duration - snap.remaining_secs).min(0.45) / 0.45).powi(2)).clamp(0.25, 1.0);
                    tf.translation = snap.pos;
                    tf.scale = Vec3::new(snap.radius * expand, snap.height * expand, snap.radius * expand);
                    if let Some(mut mat) = zone_mats.smoke_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                    }
                }
                GrenadeZoneVisualHandle::Fire(mat_h) => {
                    let pulse = 0.96 + 0.04 * (t_secs * 7.0 + snap.id as f32).sin();
                    tf.translation = snap.pos + Vec3::Y * 0.08;
                    tf.scale = Vec3::new(snap.radius * pulse, 1.0, snap.radius * pulse);
                    if let Some(mut mat) = zone_mats.fire_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                    }
                }
                GrenadeZoneVisualHandle::Vision(mat_h) => {
                    tf.translation = snap.pos + Vec3::Y * 0.10;
                    tf.scale = Vec3::new(snap.radius, 1.0, snap.radius);
                    if let Some(mut mat) = zone_mats.vision_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                    }
                }
                GrenadeZoneVisualHandle::GravityVortex(mat_h) => {
                    let pulse = 0.96 + 0.04 * (t_secs * 6.5 + snap.id as f32).sin();
                    tf.translation = snap.pos + Vec3::Y * 0.12;
                    tf.scale = Vec3::new(snap.radius * pulse, 1.0, snap.radius * pulse);
                    if let Some(mut mat) = zone_mats.vortex_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                    }
                }
                GrenadeZoneVisualHandle::TectonicWall(mat_h) => {
                    let age = (snap.total_duration - snap.remaining_secs).max(0.0);
                    let rise = (age / 0.28).clamp(0.0, 1.0);
                    let sink = (snap.remaining_secs / 0.30).clamp(0.0, 1.0);
                    let y_scale = (0.15 + 0.85 * (1.0 - (1.0 - rise).powi(3))) * sink.max(0.08);
                    tf.translation = snap.pos + Vec3::Y * (snap.height * 0.5 * y_scale);
                    tf.rotation = Quat::from_rotation_y(snap.yaw);
                    tf.scale = Vec3::new(1.0, y_scale, 1.0);
                    let dmg_ratio = if snap.max_hp > 0.0 {
                        (1.0 - (snap.hp / snap.max_hp)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if let Some(mut mat) = zone_mats.wall_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                        mat.uniforms.params.z = dmg_ratio;
                    }
                }
                GrenadeZoneVisualHandle::BioNano(mat_h) => {
                    let pulse = 0.98 + 0.02 * (t_secs * 5.0 + snap.id as f32).sin();
                    tf.translation = snap.pos + Vec3::Y * 0.11;
                    tf.scale = Vec3::new(snap.radius * pulse, 1.0, snap.radius * pulse);
                    if let Some(mut mat) = zone_mats.bionano_mats.get_mut(mat_h) {
                        mat.uniforms.params.x = t_secs;
                        mat.uniforms.params.y = frac;
                    }
                }
            }
        } else {
            safe_despawn(&mut commands, ent);
        }
    }

    for snap in &render_state.grenade_zones {
        if existing_ids.contains(&snap.id) {
            continue;
        }
        let seed = (snap.id as f32) * 0.73;
        match snap.kind {
            GrenadeZoneKind::Smoke => {
                let c = ge.smoke_color_rgb;
                let mat_h = zone_mats.smoke_mats.add(SmokeCloudMaterial {
                    uniforms: SmokeCloudUniforms {
                        base_color: Vec4::new(c.0, c.1, c.2, 1.0),
                        shadow_color: Vec4::new(c.0 * 0.62, c.1 * 0.64, c.2 * 0.68, 1.0),
                        params: Vec4::new(t_secs, 1.0, seed, ge.smoke_alpha),
                    },
                });
                let hemi_mesh = meshes.add(build_smoke_hemisphere_mesh(36, 18));
                commands
                    .spawn((
                        GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                        GrenadeZoneVisualHandle::Smoke(mat_h.clone()),
                        Mesh3d(hemi_mesh.clone()),
                        MeshMaterial3d(mat_h.clone()),
                        Transform::from_translation(snap.pos)
                            .with_scale(Vec3::new(snap.radius * 0.25, snap.height * 0.25, snap.radius * 0.25)),
                        NotShadowCaster,
                    ))
                    .with_children(|smoke_root| {
                        // لایه داخلی نیم‌کره برای عمق و حس سه‌بعدی واقعی دود از تمام زوایای دوربین
                        smoke_root.spawn((
                            Mesh3d(hemi_mesh),
                            MeshMaterial3d(mat_h),
                            Transform::from_scale(Vec3::splat(0.84)),
                            NotShadowCaster,
                        ));
                    });
            }
            GrenadeZoneKind::Fire => {
                let fc = ge.fire_core_rgb;
                let fe = ge.fire_edge_rgb;
                let mat_h = zone_mats.fire_mats.add(FireZoneMaterial {
                    uniforms: FireZoneUniforms {
                        core_color: Vec4::new(fc.0, fc.1, fc.2, 1.0),
                        edge_color: Vec4::new(fe.0, fe.1, fe.2, 1.0),
                        params: Vec4::new(t_secs, 1.0, seed, 3.2),
                    },
                });
                let flame_mat = std_materials.add(StandardMaterial {
                    base_color: Color::srgba(fc.0, fc.1, fc.2, 0.82),
                    emissive: LinearRgba::new(fc.0 * 7.5, fc.1 * 4.5, fc.2 * 1.2, 1.0),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let flame_edge_mat = std_materials.add(StandardMaterial {
                    base_color: Color::srgba(fe.0, fe.1, fe.2, 0.72),
                    emissive: LinearRgba::new(fe.0 * 6.0, fe.1 * 2.6, fe.2 * 0.6, 1.0),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    ..default()
                });
                let flame_mesh = meshes.add(Capsule3d::new(0.10, 0.45));
                commands
                    .spawn((
                        GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                        GrenadeZoneVisualHandle::Fire(mat_h.clone()),
                        Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
                        MeshMaterial3d(mat_h),
                        Transform::from_translation(snap.pos + Vec3::Y * 0.12)
                            .with_scale(Vec3::new(snap.radius, 1.0, snap.radius)),
                        PointLight {
                            color: Color::srgb(fc.0, fc.1, fc.2),
                            intensity: 220_000.0,
                            range: (snap.radius * 2.4).clamp(6.0, 18.0),
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        NotShadowCaster,
                    ))
                    .with_children(|fire_root| {
                        // زبانه‌های سه‌بعدی آتش روی کف زمین تا حتی روی کف سنگی ناهموار غار کاملاً واضح باشند
                        let inv_r = 1.0 / snap.radius.max(0.5);
                        for i in 0..8_usize {
                            let ang = (i as f32 / 8.0) * std::f32::consts::TAU;
                            let ring_d = if i % 2 == 0 { 0.48 } else { 0.24 };
                            let h = if i % 2 == 0 { 0.42 } else { 0.62 };
                            let mat = if i % 2 == 0 { flame_edge_mat.clone() } else { flame_mat.clone() };
                            fire_root.spawn((
                                Mesh3d(flame_mesh.clone()),
                                MeshMaterial3d(mat),
                                Transform::from_xyz(ang.cos() * ring_d, h * 0.55, ang.sin() * ring_d)
                                    .with_scale(Vec3::new(inv_r * 1.15, h * 1.35, inv_r * 1.15)),
                                NotShadowCaster,
                            ));
                        }
                    });
            }
            GrenadeZoneKind::Vision => {
                let vc = ge.vision_color_rgb;
                let mat_h = zone_mats.vision_mats.add(VisionZoneMaterial {
                    uniforms: VisionZoneUniforms {
                        ring_color: Vec4::new(vc.0, vc.1, vc.2, 1.0),
                        fill_color: Vec4::new(vc.0 * 0.35, vc.1 * 0.55, vc.2 * 0.45, 1.0),
                        params: Vec4::new(t_secs, 1.0, seed, 2.6),
                    },
                });
                commands.spawn((
                    GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                    GrenadeZoneVisualHandle::Vision(mat_h.clone()),
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
                    MeshMaterial3d(mat_h),
                    Transform::from_translation(snap.pos + Vec3::Y * 0.10)
                        .with_scale(Vec3::new(snap.radius, 1.0, snap.radius)),
                    NotShadowCaster,
                ));
            }
            GrenadeZoneKind::GravityVortex => {
                let vc = ge.vortex_core_rgb;
                let vr = ge.vortex_ring_rgb;
                let mat_h = zone_mats.vortex_mats.add(VortexZoneMaterial {
                    uniforms: VortexZoneUniforms {
                        core_color: Vec4::new(vc.0, vc.1, vc.2, 1.0),
                        ring_color: Vec4::new(vr.0, vr.1, vr.2, 1.0),
                        params: Vec4::new(t_secs, 1.0, seed, 3.4),
                    },
                });
                commands.spawn((
                    GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                    GrenadeZoneVisualHandle::GravityVortex(mat_h.clone()),
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
                    MeshMaterial3d(mat_h),
                    Transform::from_translation(snap.pos + Vec3::Y * 0.12)
                        .with_scale(Vec3::new(snap.radius, 1.0, snap.radius)),
                    PointLight {
                        color: Color::srgb(vc.0, vc.1, vc.2),
                        intensity: 210_000.0,
                        range: (snap.radius * 2.2).clamp(6.0, 18.0),
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    NotShadowCaster,
                ));
            }
            GrenadeZoneKind::TectonicWall => {
                let ws = ge.wall_stone_rgb;
                let wc = ge.wall_crack_rgb;
                let mat_h = zone_mats.wall_mats.add(TectonicWallMaterial {
                    uniforms: TectonicWallUniforms {
                        stone_color: Vec4::new(ws.0, ws.1, ws.2, 1.0),
                        crack_color: Vec4::new(wc.0, wc.1, wc.2, 1.0),
                        params: Vec4::new(t_secs, 1.0, 0.0, 3.2),
                    },
                });
                commands.spawn((
                    GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                    GrenadeZoneVisualHandle::TectonicWall(mat_h.clone()),
                    Mesh3d(meshes.add(Cuboid::new(
                        (snap.radius * 2.0).max(1.0),
                        snap.height.max(1.0),
                        snap.thickness.max(0.4),
                    ))),
                    MeshMaterial3d(mat_h),
                    Transform::from_translation(snap.pos + Vec3::Y * (snap.height * 0.5))
                        .with_rotation(Quat::from_rotation_y(snap.yaw)),
                ));
            }
            GrenadeZoneKind::BioNano => {
                let hc = ge.bionano_heal_rgb;
                let ac = ge.bionano_antiheal_rgb;
                let mat_h = zone_mats.bionano_mats.add(BioNanoZoneMaterial {
                    uniforms: BioNanoZoneUniforms {
                        heal_color: Vec4::new(hc.0, hc.1, hc.2, 1.0),
                        antiheal_color: Vec4::new(ac.0, ac.1, ac.2, 1.0),
                        params: Vec4::new(t_secs, 1.0, seed, 2.8),
                    },
                });
                commands.spawn((
                    GrenadeZoneVisual { id: snap.id, kind: snap.kind },
                    GrenadeZoneVisualHandle::BioNano(mat_h.clone()),
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(2.0, 2.0))),
                    MeshMaterial3d(mat_h),
                    Transform::from_translation(snap.pos + Vec3::Y * 0.11)
                        .with_scale(Vec3::new(snap.radius, 1.0, snap.radius)),
                    PointLight {
                        color: Color::srgb(hc.0, hc.1, hc.2),
                        intensity: 175_000.0,
                        range: (snap.radius * 2.1).clamp(6.0, 18.0),
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    NotShadowCaster,
                ));
            }
        }
    }
}

fn sync_electric_beams_visual_system(
    mut commands: Commands,
    time: Res<Time>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut flame_materials: ResMut<Assets<FlameBeamMaterial>>,
    mut vfx_q: ResMut<VfxEventQueue>,
    cam_q: Query<&Transform, (With<MobaCamera>, Without<PointLight>)>,
    mut light_q: Query<(&mut Transform, &mut PointLight), Without<MobaCamera>>,
    mut beam_q: Query<(Entity, &mut ElectricBeamVisual, &mut Visibility)>,
) {
    if !match_flow.is_in_game() {
        for (ent, beam_vis, _) in &beam_q {
            if let Some(le) = beam_vis.muzzle_light {
                safe_despawn(&mut commands, le);
            }
            if let Some(ie) = beam_vis.impact_light {
                safe_despawn(&mut commands, ie);
            }
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let t_sec = time.elapsed_secs();
    let dt = time.delta_secs();
    let cam_pos = cam_q.iter().next().map_or(Vec3::new(0.0, 18.0, 12.0), |tf| tf.translation);
    let mut existing = Vec::new();

    for (ent, mut beam_vis, mut vis) in &mut beam_q {
        if let Some(snap) = render_state.electric_beams.iter().find(|b| b.id == beam_vis.id && b.is_flame == beam_vis.is_flame) {
            existing.push(beam_vis.id);
            let chord = snap.end_pos - snap.start_pos;
            let len = chord.length();
            if len < 0.05 {
                *vis = Visibility::Hidden;
                continue;
            }
            let dir = chord / len;
            let mut side = dir.cross(Vec3::Y).normalize_or_zero();
            if side == Vec3::ZERO {
                side = Vec3::X;
            }
            let up_p = side.cross(dir).normalize_or_zero();

            let segs: usize = if snap.is_flame { 18 } else { 14 };
            let sides: usize = if snap.is_flame { 12 } else { 5 };
            let mut spine = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let u = i as f32 / segs as f32;
                let base = snap.start_pos.lerp(snap.end_pos, u);
                let env = (u * std::f32::consts::PI).sin();
                let jitter = if snap.is_flame {
                    let w1 = (u * 8.5 - t_sec * 18.0 + snap.id as f32 * 2.1).sin();
                    let w2 = (u * 11.0 - t_sec * 14.0).cos();
                    (side * w1 + up_p * (w2 + 0.25)) * (0.28 * u.sqrt())
                } else {
                    let j1 = (u * 23.0 + t_sec * 65.0 + snap.id as f32 * 3.1).sin();
                    let j2 = (u * 31.0 - t_sec * 52.0 + snap.id as f32 * 1.7).cos();
                    (side * j1 + up_p * j2) * (0.28 * env)
                };
                spine.push(base + jitter);
            }

            let mut positions = Vec::with_capacity((segs + 1) * sides);
            let mut normals = Vec::with_capacity((segs + 1) * sides);
            let mut uvs = Vec::with_capacity((segs + 1) * sides);
            let mut indices = Vec::with_capacity(segs * sides * 6);
            for (i, &p) in spine.iter().enumerate() {
                let v_coord = i as f32 / segs as f32;
                let tang = if i == 0 {
                    (spine[1] - spine[0]).normalize_or_zero()
                } else if i == segs {
                    (spine[segs] - spine[segs - 1]).normalize_or_zero()
                } else {
                    (spine[i + 1] - spine[i - 1]).normalize_or_zero()
                };
                let td = if tang == Vec3::ZERO { dir } else { tang };
                let mut n1 = td.cross(Vec3::Y).normalize_or_zero();
                if n1 == Vec3::ZERO {
                    n1 = Vec3::X;
                }
                let n2 = n1.cross(td).normalize_or_zero();
                for s in 0..sides {
                    let u_coord = s as f32 / sides as f32;
                    let ang = u_coord * std::f32::consts::TAU;
                    let norm = (n1 * ang.cos() + n2 * ang.sin()).normalize_or_zero();
                    let r_here = if snap.is_flame {
                        0.06 + v_coord.powf(0.82) * 0.52
                    } else {
                        0.055
                    };
                    let v = p + norm * r_here;
                    positions.push([v.x, v.y, v.z]);
                    normals.push([norm.x, norm.y, norm.z]);
                    uvs.push([u_coord, v_coord]);
                }
            }
            for i in 0..segs {
                let ra = (i * sides) as u32;
                let rb = ((i + 1) * sides) as u32;
                for s in 0..sides {
                    let sn = ((s + 1) % sides) as u32;
                    let su = s as u32;
                    indices.push(ra + su);
                    indices.push(rb + su);
                    indices.push(rb + sn);
                    indices.push(ra + su);
                    indices.push(rb + sn);
                    indices.push(ra + sn);
                }
            }
            if let Some(mut mesh) = meshes.get_mut(&beam_vis.mesh_handle) {
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
                mesh.insert_indices(bevy::mesh::Indices::U32(indices));
            }

            if snap.is_flame {
                if let Some(ref fm_handle) = beam_vis.flame_mat {
                    if let Some(mut fm) = flame_materials.get_mut(fm_handle) {
                        fm.uniforms.camera_pos = Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0);
                        fm.uniforms.params.x = t_sec;
                        fm.uniforms.params.w = if snap.hit_any { 1.0 } else { 0.0 };
                    }
                }
                let flicker = 0.82 + 0.36 * (t_sec * 37.0).sin() * (t_sec * 23.0).cos();
                if let Some(le) = beam_vis.muzzle_light {
                    if let Ok((mut ltf, mut pl)) = light_q.get_mut(le) {
                        ltf.translation = snap.start_pos.lerp(snap.end_pos, 0.28);
                        pl.intensity = 18000.0 * flicker;
                    }
                }
                if let Some(ie) = beam_vis.impact_light {
                    if let Ok((mut itf, mut pl)) = light_q.get_mut(ie) {
                        itf.translation = snap.end_pos + Vec3::Y * 0.25;
                        pl.intensity = if snap.hit_any { 24000.0 * flicker } else { 0.0 };
                    }
                }
                beam_vis.particle_emit_timer -= dt;
                if beam_vis.particle_emit_timer <= 0.0 {
                    beam_vis.particle_emit_timer = 0.06;
                    vfx_q.0.push(ClientVfxEvent::FlameStreamStep {
                        start: snap.start_pos,
                        end: snap.end_pos,
                        hit_any: snap.hit_any,
                    });
                }
            }

            *vis = Visibility::Visible;
        } else {
            if let Some(le) = beam_vis.muzzle_light {
                safe_despawn(&mut commands, le);
            }
            if let Some(ie) = beam_vis.impact_light {
                safe_despawn(&mut commands, ie);
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for snap in &render_state.electric_beams {
        if !existing.contains(&snap.id) {
            let mesh_handle = meshes.add(Mesh::new(
                bevy::mesh::PrimitiveTopology::TriangleList,
                bevy::asset::RenderAssetUsages::MAIN_WORLD | bevy::asset::RenderAssetUsages::RENDER_WORLD,
            ));
            if snap.is_flame {
                let flame_mat = flame_materials.add(FlameBeamMaterial {
                    uniforms: FlameBeamUniforms {
                        core_color: Vec4::new(1.0, 0.94, 0.65, 1.0),
                        edge_color: Vec4::new(1.0, 0.22, 0.02, 1.0),
                        camera_pos: Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0),
                        params: Vec4::new(t_sec, 4.4, 11.0, if snap.hit_any { 1.0 } else { 0.0 }),
                    },
                });
                let muzzle_light = commands
                    .spawn((
                        PointLight {
                            color: Color::srgb(1.0, 0.48, 0.10),
                            intensity: 18000.0,
                            range: 10.5,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(snap.start_pos.lerp(snap.end_pos, 0.28)),
                    ))
                    .id();
                let impact_light = commands
                    .spawn((
                        PointLight {
                            color: Color::srgb(1.0, 0.38, 0.06),
                            intensity: if snap.hit_any { 24000.0 } else { 0.0 },
                            range: 12.0,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(snap.end_pos + Vec3::Y * 0.25),
                    ))
                    .id();
                commands.spawn((
                    ElectricBeamVisual {
                        id: snap.id,
                        is_flame: true,
                        mesh_handle: mesh_handle.clone(),
                        flame_mat: Some(flame_mat.clone()),
                        muzzle_light: Some(muzzle_light),
                        impact_light: Some(impact_light),
                        particle_emit_timer: 0.0,
                    },
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(flame_mat),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    NotShadowCaster,
                ));
            } else {
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgba(0.55, 0.92, 1.0, 0.95),
                    emissive: LinearRgba::new(1.5, 7.5, 16.0, 1.0),
                    alpha_mode: AlphaMode::Add,
                    unlit: true,
                    ..default()
                });
                commands.spawn((
                    ElectricBeamVisual {
                        id: snap.id,
                        is_flame: false,
                        mesh_handle: mesh_handle.clone(),
                        flame_mat: None,
                        muzzle_light: None,
                        impact_light: None,
                        particle_emit_timer: 0.0,
                    },
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(mat),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                    NotShadowCaster,
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn environment_vfx_and_water_animation_system(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut swing_wheel_q: Query<(&mut Transform, &SwingPulleyWheel), (Without<FlowingWaterStreak>, Without<CascadingWaterfallSheet>, Without<AnimatedCrystalCore>, Without<AmbientFloatingMote>, Without<WaterRippleRing>, Without<SwingRingIndicator>)>,
    mut swing_ring_q: Query<(&mut Transform, &SwingRingIndicator), (Without<FlowingWaterStreak>, Without<CascadingWaterfallSheet>, Without<AnimatedCrystalCore>, Without<AmbientFloatingMote>, Without<WaterRippleRing>, Without<SwingPulleyWheel>)>,
    mut streak_query: Query<(&mut Transform, &FlowingWaterStreak), Without<CascadingWaterfallSheet>>,
    mut waterfall_query: Query<
        (&mut Transform, &CascadingWaterfallSheet),
        Without<FlowingWaterStreak>,
    >,
    mut crystal_query: Query<
        (&mut Transform, &AnimatedCrystalCore),
        (Without<FlowingWaterStreak>, Without<CascadingWaterfallSheet>),
    >,
    mut mote_query: Query<
        (&mut Transform, &AmbientFloatingMote),
        (
            Without<FlowingWaterStreak>,
            Without<CascadingWaterfallSheet>,
            Without<AnimatedCrystalCore>,
        ),
    >,
    mut ripple_query: Query<
        (Entity, &mut Transform, &mut WaterRippleRing),
        (
            Without<FlowingWaterStreak>,
            Without<CascadingWaterfallSheet>,
            Without<AnimatedCrystalCore>,
            Without<AmbientFloatingMote>,
        ),
    >,
) {
    let t = time.elapsed_secs();

    // ۱. حرکت پیوسته رگه‌های جریان آب روی برکه‌ها و جویبارها
    for (mut tf, streak) in &mut streak_query {
        let u = ((t / streak.cycle_secs) + streak.phase).fract();
        tf.translation = streak.origin + streak.travel_vec * u;
        let pulse = (u * PI).sin().max(0.15);
        tf.scale = Vec3::new(1.0, 1.0, 0.6 + pulse * 0.7);
    }

    // ۲. ریزش پیوسته ورقه‌های آبشارها
    for (mut tf, sheet) in &mut waterfall_query {
        let u = (t * sheet.speed + sheet.phase).fract();
        tf.translation = sheet.top_pos - Vec3::Y * (u * sheet.drop_height);
    }

    // ۳. چرخش و شناور بودن کریستال‌های Ancient و برج‌های دفاعی
    for (mut tf, crystal) in &mut crystal_query {
        tf.translation.y =
            crystal.base_y + (t * crystal.bob_speed + crystal.phase).sin() * crystal.bob_amp;
        tf.rotation = Quat::from_rotation_y(t * crystal.rot_speed + crystal.phase);
    }

    // ۴. حرکت نرم ذرات معلق جادویی و ابرهای اطراف دره
    for (mut tf, mote) in &mut mote_query {
        let phase = t * mote.freq + mote.phase;
        tf.translation = mote.base_pos
            + Vec3::new(
                phase.sin() * mote.drift_amp.x,
                (phase * 1.3).cos() * mote.drift_amp.y,
                (phase * 0.85).cos() * mote.drift_amp.z,
            );
    }

    // ۵. گسترش و محو شدن حلقه‌های موج سطح آب (Water Ripple Rings)
    for (entity, mut tf, mut ripple) in &mut ripple_query {
        ripple.timer.tick(time.delta());
        let frac = ripple.timer.fraction();
        let s = ripple.start_scale.lerp(ripple.end_scale, frac);
        tf.scale = Vec3::new(s, (1.0 - frac).max(0.05), s);
        if ripple.timer.is_finished() {
            safe_despawn(&mut commands, entity);
        }
    }

    for (mut tf, wheel) in &mut swing_wheel_q {
        tf.rotate_local_y(wheel.spin_speed * time.delta_secs());
    }
    for (mut tf, ring) in &mut swing_ring_q {
        let blink = (t * ring.pulse_speed).sin() * 0.5 + 0.5;
        let scale = ring.base_scale * (0.85 + 0.25 * blink);
        tf.scale = Vec3::new(scale, 1.0, scale);
        if let Some(mut mat) = materials.get_mut(&ring.mat_handle) {
            let mult = 0.25 + 1.15 * blink;
            mat.emissive = LinearRgba::new(
                ring.emissive_rgb.0 * mult,
                ring.emissive_rgb.1 * mult,
                ring.emissive_rgb.2 * mult,
                1.0,
            );
            mat.base_color = mat.base_color.with_alpha(0.30 + 0.65 * blink);
        }
    }


}

fn spawn_water_ripple_and_droplets(
    commands: &mut Commands,
    config: &GameConfig,
    render_state: &mut ClientRenderState,
    shared_fx: &SharedFxAssets,
    water_pos: Vec3,
    intensity: f32,
) {
    // فقط ذرات ظریف پاشش آب (بدون حلقه‌ها و دایره‌های مزاحم دور کاراکتر)
    if intensity >= 0.9 {
        let drop_count = ((intensity * 9.0) as u32).clamp(6, 18);
        let drop_mat = shared_fx.water_droplet_mat.clone();
        let drop_mesh = shared_fx.water_droplet_mesh.clone();

        for _ in 0..drop_count {
            let rx = render_state.next_fx_rand();
            let ry = render_state.next_fx_rand();
            let rz = render_state.next_fx_rand();
            let vel = Vec3::new(
                (rx - 0.5) * 3.0 * intensity,
                (1.8 + ry * 2.2) * intensity,
                (rz - 0.5) * 3.0 * intensity,
            );
            commands.spawn((
                Mesh3d(drop_mesh.clone()),
                MeshMaterial3d(drop_mat.clone()),
                particle_physics_bundle(config, water_pos + Vec3::Y * 0.08, vel, 0.38, true),
                NotShadowCaster,
            ));
        }
    }
}

// -----------------------------------------------------------------------------
// بارگذاری انیمیشن‌ها همراه با بررسی وجود تمام کلیپ‌های تعریف‌شده در کانفیگ
// -----------------------------------------------------------------------------

fn resolve_local_selected_hero<'a>(
    config: &'a GameConfig,
    match_flow: &ClientMatchFlow,
    hero_hud: &LatestHeroSnapshot,
) -> Option<&'a moba_shared::HeroDef> {
    if let (Some(slot), Some(snap)) = (match_flow.your_slot, match_flow.snapshot.as_ref()) {
        if let Some(lp) = snap.players.get(slot) {
            if let Some(ref hid) = lp.selected_hero_id {
                if let Some(h) = config.heroes.iter().find(|h| &h.id == hid) {
                    return Some(h);
                }
            }
        }
    }
    if match_flow.is_in_game() {
        if let Some(h) = config.heroes.iter().find(|h| h.id == hero_hud.0.hero_id) {
            return Some(h);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn load_gltf_and_build_graph(
    mut commands: Commands,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    mut render_state: ResMut<ClientRenderState>,
    mut weapon_status: ResMut<WeaponAttachmentStatus>,
    mut gltf_handle: Option<ResMut<SoldierGltfHandle>>,
    gltf_assets: Res<Assets<Gltf>>,
    clip_assets: Res<Assets<AnimationClip>>,
    mut animation_graphs: ResMut<Assets<AnimationGraph>>,
    assets_ready: Option<Res<SoldierAnimationAssets>>,
    old_soldier_q: Query<Entity, With<SoldierMarker>>,
    old_upper_q: Query<Entity, With<UpperBodyAnimationPlayer>>,
) {
    let selected_hero_opt = resolve_local_selected_hero(&config, &match_flow, &hero_hud);
    let desired_hero_id = selected_hero_opt
        .map(|h| h.id.clone())
        .unwrap_or_else(|| config.active_hero(0).id.clone());
    let desired_model_path = selected_hero_opt
        .map(|h| h.model_path.clone())
        .unwrap_or_else(|| config.animations.model_path.clone());
    let desired_scale = selected_hero_opt
        .map(|h| h.hero_scale)
        .unwrap_or_else(|| config.active_hero(0).hero_scale);

    let Some(ref mut handle_res) = gltf_handle else { return };
    if handle_res.model_path != desired_model_path {
        handle_res.model_path = desired_model_path.clone();
        handle_res.handle = asset_server.load(&desired_model_path);
    }

    if let Some(ref ready) = assets_ready {
        if ready.model_path == desired_model_path
            && ready.hero_id == desired_hero_id
            && !old_soldier_q.is_empty()
        {
            return;
        }
    }

    let Some(gltf) = gltf_assets.get(&handle_res.handle) else { return };

    let mut graph = AnimationGraph::new();
    let mut nodes = HashMap::new();
    let mut durations = HashMap::new();

    for (name, clip_handle) in &gltf.named_animations {
        let Some(clip) = clip_assets.get(clip_handle) else {
            return;
        };
        let node_index = graph.add_clip(clip_handle.clone(), 1.0, graph.root);
        nodes.insert(name.to_string(), node_index);
        durations.insert(name.to_string(), clip.duration());
        println!(
            "انیمیشن بارگذاری شد ({}): '{}' (مدت‌زمان GLB: {:.3}s)",
            desired_model_path,
            name,
            clip.duration()
        );
    }

    for expected_anim in config.animations.clip_durations.keys() {
        assert!(
            nodes.contains_key(expected_anim),
            "خطای بحرانی: انیمیشن '{}' که در config.ron تعریف شده در فایل '{}' وجود ندارد!",
            expected_anim,
            desired_model_path
        );
    }

    for ent in &old_soldier_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &old_upper_q {
        safe_despawn(&mut commands, ent);
    }
    weapon_status.attached = false;
    weapon_status.hand_entity = None;
    render_state.previous_lower_anim.clear();
    render_state.previous_upper_anim.clear();
    render_state.neutral_hips_twist = None;

    let graph_handle = animation_graphs.add(graph);
    commands.insert_resource(SoldierAnimationAssets {
        model_path: desired_model_path,
        hero_id: desired_hero_id,
        graph_handle,
        nodes,
        durations,
    });

    let spawn_pos = render_state.soldier_pos;
    commands.spawn((
        WorldAssetRoot(gltf.scenes[0].clone()),
        SoldierMarker,
        Transform::from_translation(spawn_pos).with_scale(Vec3::splat(desired_scale)),
    ));
}

fn is_upper_body_bone_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("spine")
        || n.contains("chest")
        || n.contains("torso")
        || n.contains("rib")
        || n.contains("neck")
        || n.contains("head")
        || n.contains("shoulder")
        || n.contains("clavicle")
        || n.contains("collar")
        || n.contains("arm")
        || n.contains("forearm")
        || n.contains("elbow")
        || n.contains("hand")
        || n.contains("wrist")
        || n.contains("palm")
        || n.contains("finger")
        || n.contains("thumb")
        || n.contains("index")
        || n.contains("middle")
        || n.contains("ring")
        || n.contains("pinky")
}

fn is_upper_body_in_hierarchy(
    entity: Entity,
    names: &Query<&Name>,
    parents: &Query<&ChildOf>,
) -> bool {
    let mut curr = entity;
    for _ in 0..32 {
        if let Ok(name) = names.get(curr) {
            let n = name.as_str().to_lowercase();
            if n.contains("hips")
                || n.contains("pelvis")
                || n.contains("upleg")
                || n.contains("thigh")
                || n.contains("calf")
                || n.contains("foot")
            {
                return false;
            }
            if is_upper_body_bone_name(name.as_str()) {
                return true;
            }
        }
        if let Ok(child_of) = parents.get(curr) {
            curr = child_of.parent();
        } else {
            break;
        }
    }
    false
}

fn attach_split_body_animation_graphs(
    mut commands: Commands,
    all_players_query: Query<(Entity, Option<&AnimationGraphHandle>, Option<&LowerBodyAnimationPlayer>), With<AnimationPlayer>>,
    soldier_marker_query: Query<Entity, With<SoldierMarker>>,
    upper_player_query: Query<Entity, With<UpperBodyAnimationPlayer>>,
    mut target_query: Query<(Entity, &mut AnimatedBy)>,
    names_query: Query<&Name>,
    parents_query: Query<&ChildOf>,
    anim_assets: Option<Res<SoldierAnimationAssets>>,
) {
    let Some(anim_assets) = anim_assets else { return };

    let mut lower_ent_opt: Option<Entity> = None;
    for (p_ent, graph_opt, lower_opt) in &all_players_query {
        let mut cur = p_ent;
        let mut belongs_to_soldier = soldier_marker_query.contains(cur);
        while !belongs_to_soldier {
            if let Ok(parent) = parents_query.get(cur) {
                cur = parent.parent();
                if soldier_marker_query.contains(cur) {
                    belongs_to_soldier = true;
                    break;
                }
            } else {
                break;
            }
        }
        if !belongs_to_soldier {
            continue;
        }
        lower_ent_opt = Some(p_ent);
        if lower_opt.is_none() || graph_opt.map_or(true, |g| g.0 != anim_assets.graph_handle) {
            commands.entity(p_ent).insert((
                AnimationGraphHandle(anim_assets.graph_handle.clone()),
                AnimationTransitions::new(),
                LowerBodyAnimationPlayer,
            ));
        }
        break;
    }

    let Some(lower_player_entity) = lower_ent_opt else { return };

    let upper_player_entity = if let Ok(existing_upper) = upper_player_query.single() {
        existing_upper
    } else {
        commands
            .spawn((
                AnimationPlayer::default(),
                AnimationGraphHandle(anim_assets.graph_handle.clone()),
                AnimationTransitions::new(),
                UpperBodyAnimationPlayer,
            ))
            .id()
    };

    // اصلاح خودکار استخوان‌های بالاتنه حتی اگر با تأخیر لود شده باشند
    for (bone_entity, mut animated_by) in &mut target_query {
        if animated_by.0 == lower_player_entity {
            if let Ok(bname) = names_query.get(bone_entity) {
                let ln = bname.as_str().to_lowercase();
                if ln.contains("hips") || ln.contains("pelvis") {
                    commands.entity(bone_entity).insert(SoldierHipsBone);
                }
            }
            if is_upper_body_in_hierarchy(bone_entity, &names_query, &parents_query) {
                animated_by.0 = upper_player_entity;
                let parent_is_upper = parents_query
                    .get(bone_entity)
                    .ok()
                    .map(|pr| is_upper_body_in_hierarchy(pr.parent(), &names_query, &parents_query))
                    .unwrap_or(false);
                if !parent_is_upper {
                    commands.entity(bone_entity).insert(SoldierSpineRootBone);
                }
            }
        }
    }
}

// -----------------------------------------------------------------------------
// ساخت اسلحه افقی با Bevy و تراز در راستای دست و هدف
// -----------------------------------------------------------------------------

fn attach_weapon_to_left_hand(
    mut commands: Commands,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    spectator: Res<ClientSpectatorState>,
    render_state: Res<ClientRenderState>,
    hero_state: Res<LatestHeroSnapshot>,
    mut status: ResMut<WeaponAttachmentStatus>,
    tuner: Res<WeaponTuner>,
    soldier_marker_query: Query<(), With<SoldierMarker>>,
    parents_query: Query<&ChildOf>,
    hand_query: Query<(Entity, &Name)>,
    mut existing_weapon_q: Query<(Entity, &mut AttachedWeaponKind), With<WeaponRoot>>,
    mut primary_vis_q: Query<&mut Visibility, (With<PrimaryWeaponVisualSlot>, Without<PistolWeaponVisualSlot>)>,
    mut pistol_vis_q: Query<&mut Visibility, (With<PistolWeaponVisualSlot>, Without<PrimaryWeaponVisualSlot>)>,
) {
    if !match_flow.is_in_game() {
        return;
    }
    if spectator.is_spectator {
        for (w_ent, _) in &existing_weapon_q {
            safe_despawn(&mut commands, w_ent);
        }
        status.attached = false;
        status.hand_entity = None;
        return;
    }

    let hero_cfg = config
        .heroes
        .iter()
        .find(|h| h.id == hero_state.0.hero_id)
        .unwrap_or_else(|| config.active_hero(0));
    let want_right_hand = match render_state.upper_action {
        UpperBodyAction::Reloading => true,
        UpperBodyAction::None => {
            hero_state.0.active_weapon != ActiveWeaponSlot::Pistol
                && render_state.current_locomotion.starts_with("run_")
                && hero_cfg.weapon_models.run_upper_anim == "same"
        }
        _ => false,
    };

    let find_soldier_hand = |right_side: bool| -> Option<Entity> {
        for (entity, name) in &hand_query {
            let n = name.as_str().to_lowercase();
            let is_target_side = if right_side {
                n.contains("right") || n.contains("_r") || n.contains(".r") || n.contains("r_")
            } else {
                n.contains("left") || n.contains("_l") || n.contains(".l") || n.contains("l_")
            };
            let is_hand = n.contains("hand") || n.contains("wrist") || n.contains("palm");
            let is_finger = n.contains("thumb")
                || n.contains("index")
                || n.contains("middle")
                || n.contains("ring")
                || n.contains("pinky")
                || n.contains("finger")
                || n.contains("twist");
            if is_hand && is_target_side && !is_finger {
                let mut cur = entity;
                let mut belongs_to_soldier = soldier_marker_query.contains(cur);
                while !belongs_to_soldier {
                    if let Ok(parent) = parents_query.get(cur) {
                        cur = parent.parent();
                        if soldier_marker_query.contains(cur) {
                            belongs_to_soldier = true;
                            break;
                        }
                    } else {
                        break;
                    }
                }
                if belongs_to_soldier {
                    return Some(entity);
                }
            }
        }
        None
    };

    let is_pistol = hero_state.0.weapon_kind == WeaponKind::Pistol;
    let mut existing_valid_root: Option<Entity> = None;
    for (w_ent, mut attached_info) in &mut existing_weapon_q {
        if attached_info.hero_id != hero_state.0.hero_id {
            // فقط هنگام تعویض هیرو مدل‌های قبلی پاک و مدل‌های هیروی جدید ساخته می‌شوند
            safe_despawn(&mut commands, w_ent);
            status.attached = false;
            status.hand_entity = None;
        } else {
            existing_valid_root = Some(w_ent);
            if attached_info.active_kind != hero_state.0.weapon_kind {
                attached_info.active_kind = hero_state.0.weapon_kind;
                for mut v in &mut primary_vis_q {
                    *v = if is_pistol { Visibility::Hidden } else { Visibility::Inherited };
                }
                for mut v in &mut pistol_vis_q {
                    *v = if is_pistol { Visibility::Inherited } else { Visibility::Hidden };
                }
            }
        }
    }

    if let Some(w_ent) = existing_valid_root {
        // جابه‌جایی دست (مثلاً هنگام Reload یا Sprint) بدون حذف و بارگذاری مجدد مدل GLB!
        if status.attached_right_hand != want_right_hand {
            if let Some(target_hand) = find_soldier_hand(want_right_hand) {
                commands.entity(target_hand).add_child(w_ent);
                status.attached_right_hand = want_right_hand;
                status.hand_entity = Some(target_hand);
            }
        }
        status.attached = true;
        return;
    }

    let Some(hand_ent) = find_soldier_hand(want_right_hand) else {
        return;
    };

    let weapon_kind = hero_state.0.weapon_kind;
    let m_off = config.weapon_tuner.muzzle_local_offset;
    let primary_def = &hero_cfg.weapon_models.primary;
    let pistol_def = &hero_cfg.weapon_models.pistol;
    assert!(
        custom_glb_exists(&primary_def.model_path),
        "خطای بحرانی: فایل مدل GLB سلاح اصلی '{}' پیدا نشد!",
        primary_def.model_path
    );
    assert!(
        custom_glb_exists(&pistol_def.model_path),
        "خطای بحرانی: فایل مدل GLB پیستول '{}' پیدا نشد!",
        pistol_def.model_path
    );

    // هر دو مدل سلاح اصلی و پیستول فقط یک‌بار ساخته و در حافظه نگه داشته می‌شوند و تعویض سلاح صرفاً با تغییر Visibility انجام می‌شود
    commands.entity(hand_ent).with_children(|parent| {
        parent
            .spawn((
                WeaponRoot,
                AttachedWeaponKind {
                    hero_id: hero_state.0.hero_id.clone(),
                    active_kind: weapon_kind,
                },
                Transform {
                    translation: tuner.offset,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(tuner.scale),
                },
                Visibility::Inherited,
            ))
            .with_children(|weapon| {
                let mut primary_glb = glb_model_bundle(
                    &asset_server,
                    &primary_def.model_path,
                    &primary_def.model_transform,
                );
                primary_glb.1 = model_transform_to_bevy(&primary_def.model_transform);
                primary_glb.2 = if is_pistol { Visibility::Hidden } else { Visibility::Inherited };
                weapon.spawn((PrimaryWeaponVisualSlot, primary_glb));

                let mut pistol_glb = glb_model_bundle(
                    &asset_server,
                    &pistol_def.model_path,
                    &pistol_def.model_transform,
                );
                pistol_glb.1 = model_transform_to_bevy(&pistol_def.model_transform);
                pistol_glb.2 = if is_pistol { Visibility::Inherited } else { Visibility::Hidden };
                weapon.spawn((PistolWeaponVisualSlot, pistol_glb));

                weapon.spawn((
                    MuzzlePoint,
                    Transform::from_xyz(m_off.0, m_off.1, m_off.2),
                    Visibility::Inherited,
                ));
            });
    });

    status.attached = true;
    status.attached_right_hand = want_right_hand;
    status.hand_entity = Some(hand_ent);
}

fn align_weapon_horizontally_system(
    config: Res<GameConfig>,
    hero_state: Res<LatestHeroSnapshot>,
    status: Res<WeaponAttachmentStatus>,
    tuner: Res<WeaponTuner>,
    render_state: Res<ClientRenderState>,
    soldier_query: Query<(Entity, &Transform), (With<SoldierMarker>, Without<WeaponRoot>)>,
    parents_query: Query<&ChildOf>,
    transforms_query: Query<&Transform, Without<WeaponRoot>>,
    mut weapon_query: Query<&mut Transform, With<WeaponRoot>>,
) {
    let Some(hand_entity) = status.hand_entity else { return };
    let Ok((soldier_ent, soldier_tf)) = soldier_query.single() else { return };
    let Ok(mut weapon_tf) = weapon_query.single_mut() else { return };

    let mut hand_world_rot = Quat::IDENTITY;
    let mut cur = hand_entity;
    for _ in 0..32 {
        if let Ok(tf) = transforms_query.get(cur) {
            hand_world_rot = tf.rotation * hand_world_rot;
        }
        if cur == soldier_ent {
            break;
        }
        if let Ok(parent) = parents_query.get(cur) {
            cur = parent.parent();
        } else {
            break;
        }
    }

    let hero_forward =
        Vec3::new(soldier_tf.back().x, 0.0, soldier_tf.back().z).normalize_or_zero();
    if hero_forward.length_squared() < 0.001 {
        return;
    }

    let is_sprint_pose = status.attached_right_hand
        && render_state.upper_action == UpperBodyAction::None
        && render_state.current_locomotion.starts_with("run_");

    let sprint_rot = if is_sprint_pose {
        let hero_cfg = config
            .heroes
            .iter()
            .find(|h| h.id == hero_state.0.hero_id)
            .unwrap_or_else(|| config.active_hero(0));
        let sr = hero_cfg.weapon_models.sprint_rotation_deg;
        Quat::from_euler(
            EulerRot::YXZ,
            sr.1.to_radians(),
            sr.0.to_radians(),
            sr.2.to_radians(),
        )
    } else {
        Quat::IDENTITY
    };
    let pitch_rot = if is_sprint_pose {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_x(render_state.smoothed_aim_pitch)
    };

    let desired_world_rot = Transform::IDENTITY
        .looking_to(hero_forward, Vec3::Y)
        .rotation
        * pitch_rot
        * sprint_rot;

    let user_rot_offset = Quat::from_euler(
        EulerRot::YXZ,
        tuner.rotation.y.to_radians(),
        tuner.rotation.x.to_radians(),
        tuner.rotation.z.to_radians(),
    );

    let so = if is_sprint_pose {
        let hero_cfg = config
            .heroes
            .iter()
            .find(|h| h.id == hero_state.0.hero_id)
            .unwrap_or_else(|| config.active_hero(0));
        let s = hero_cfg.weapon_models.sprint_offset;
        Vec3::new(s.0, s.1, s.2)
    } else {
        Vec3::ZERO
    };
    weapon_tf.translation = tuner.offset + so;
    weapon_tf.rotation = hand_world_rot.inverse() * desired_world_rot * user_rot_offset;
    weapon_tf.scale = Vec3::splat(tuner.scale);
}

#[derive(Component)]
struct HorizontalWeaponAlign {
    root_entity: Entity,
    hand_entity: Entity,
}

fn align_other_weapons_horizontally_system(
    tuner: Res<WeaponTuner>,
    root_transforms: Query<&Transform, Without<HorizontalWeaponAlign>>,
    global_transforms: Query<&GlobalTransform>,
    mut weapon_query: Query<(&HorizontalWeaponAlign, &mut Transform)>,
) {
    let user_rot_offset = Quat::from_euler(
        EulerRot::YXZ,
        tuner.rotation.y.to_radians(),
        tuner.rotation.x.to_radians(),
        tuner.rotation.z.to_radians(),
    );
    for (align, mut weapon_tf) in &mut weapon_query {
        let Ok(root_tf) = root_transforms.get(align.root_entity) else { continue };
        let Ok(hand_gtf) = global_transforms.get(align.hand_entity) else { continue };
        let hero_forward = Vec3::new(root_tf.back().x, 0.0, root_tf.back().z).normalize_or_zero();
        if hero_forward.length_squared() < 0.001 {
            continue;
        }
        let desired_world_rot = Transform::IDENTITY.looking_to(hero_forward, Vec3::Y).rotation;
        let (_, hand_world_rot, _) = hand_gtf.to_scale_rotation_translation();
        weapon_tf.translation = tuner.offset;
        weapon_tf.rotation = hand_world_rot.inverse() * desired_world_rot * user_rot_offset;
        weapon_tf.scale = Vec3::splat(tuner.scale);
    }
}

fn weapon_live_calibration_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    chat_state: Res<ChatUiState>,
    spectator: Res<ClientSpectatorState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tuner: ResMut<WeaponTuner>,
) {
    if chat_state.is_open || spectator.is_spectator {
        return;
    }
    let dt = time.delta_secs();

    let move_speed = config.weapon_tuner.calibration_move_speed * dt;
    let rot_speed = config.weapon_tuner.calibration_rot_speed_deg * dt;

    if keyboard.pressed(KeyCode::KeyI) {
        tuner.offset.z -= move_speed;
    }
    if keyboard.pressed(KeyCode::KeyK) {
        tuner.offset.z += move_speed;
    }
    if keyboard.pressed(KeyCode::KeyJ) {
        tuner.offset.x -= move_speed;
    }
    if keyboard.pressed(KeyCode::KeyL) {
        tuner.offset.x += move_speed;
    }
    if keyboard.pressed(KeyCode::KeyU) {
        tuner.offset.y += move_speed;
    }
    if keyboard.pressed(KeyCode::KeyO) {
        tuner.offset.y -= move_speed;
    }

    if keyboard.pressed(KeyCode::ArrowLeft) {
        tuner.rotation.y += rot_speed;
    }
    if keyboard.pressed(KeyCode::ArrowRight) {
        tuner.rotation.y -= rot_speed;
    }
    if keyboard.pressed(KeyCode::ArrowUp) {
        tuner.rotation.x += rot_speed;
    }
    if keyboard.pressed(KeyCode::ArrowDown) {
        tuner.rotation.x -= rot_speed;
    }

    if keyboard.just_pressed(KeyCode::KeyP) {
        println!(
            "Offset: ({:.3}, {:.3}, {:.3}), Rotation: ({:.1}, {:.1}, {:.1})",
            tuner.offset.x,
            tuner.offset.y,
            tuner.offset.z,
            tuner.rotation.x,
            tuner.rotation.y,
            tuner.rotation.z
        );
    }
}

// -----------------------------------------------------------------------------
// ارسال ورودی به سرور و دریافت وضعیت Authoritative از سرور
// -----------------------------------------------------------------------------

#[derive(SystemParam)]
struct SampleInputExtraParams<'w, 's> {
    render_state: Res<'w, ClientRenderState>,
    courier_ctrl: ResMut<'w, CourierControlState>,
    inspected: ResMut<'w, InspectedUnit>,
    hero_move_target: ResMut<'w, HeroClickMoveTarget>,
    prediction: ResMut<'w, ClientPhysicsPredictionState>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    audio_q: ResMut<'w, AudioEventQueue>,
    teleport_preview: ResMut<'w, TeleportPreviewState>,
    grenade_preview: ResMut<'w, GrenadePreviewState>,
    drag_bridge: ResMut<'w, InventoryDragDropBridge>,
    hero_hud_rel_q: Query<'w, 's, &'static RelativeCursorPosition, With<HeroHudRoot>>,
    soldier_root_query: Query<'w, 's, &'static GlobalTransform, With<SoldierMarker>>,
    demo_session: ResMut<'w, demo_client::ActiveDemoSession>,
    outgoing: ResMut<'w, ShopOutgoingQueue>,
}

fn client_sample_input_system(
    match_flow: Res<ClientMatchFlow>,
    match_result: Res<LatestMatchResult>,
    spectator: Res<ClientSpectatorState>,
    pause_state: Res<LatestPauseState>,
    chat_state: Res<ChatUiState>,
    mut shop_ui: ResMut<ShopUiState>,
    settings_ui: Res<SettingsUiState>,
    vertical_aim_key: Res<VerticalAimKeyState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    camera_control: Res<CameraControlState>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    muzzle_query: Query<&GlobalTransform, With<MuzzlePoint>>,
    mut ex: SampleInputExtraParams,
) {
    if !match_flow.is_in_game() || match_result.0.is_some() || spectator.is_spectator {
        return;
    }
    if chat_state.is_open || pause_state.0.phase != PausePhase::Running {
        ex.prediction.latest_input = Some(ClientInputCommand {
            move_input: Vec3::ZERO,
            shift_held: false,
            toggle_crouch_just_pressed: false,
            reload_just_pressed: false,
            grenade_just_pressed: false,
            space_just_pressed: false,
            space_held: false,
            vertical_aim_held: false,
            switch_weapon_just_pressed: false,
            fire_just_pressed: false,
            fire_held: false,
            aim_ray_origin: Vec3::ZERO,
            aim_ray_dir: Vec3::NEG_Z,
            has_aim_ray: false,
            client_muzzle_world_pos: None,
        });
        return;
    }
    let mut move_vec = Vec3::ZERO;
    if keyboard.pressed(KeyCode::KeyW) {
        move_vec.z -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyS) {
        move_vec.z += 1.0;
    }
    if keyboard.pressed(KeyCode::KeyA) {
        move_vec.x -= 1.0;
    }
    if keyboard.pressed(KeyCode::KeyD) {
        move_vec.x += 1.0;
    }
    if let Some(synced_target) = ex.demo_session.pending_hero_move_target_sync.take() {
        ex.hero_move_target.0 = synced_target;
    }
    let had_move_target = ex.hero_move_target.0.is_some();
    if ex.drag_bridge.clear_hero_move_target {
        ex.hero_move_target.0 = None;
        ex.drag_bridge.clear_hero_move_target = false;
    }
    let wasd_pressed = move_vec.length_squared() > 0.01;
    if wasd_pressed {
        ex.hero_move_target.0 = None;
    } else if let Some(target) = ex.hero_move_target.0 {
        let delta = Vec3::new(
            target.x - ex.render_state.soldier_pos.x,
            0.0,
            target.z - ex.render_state.soldier_pos.z,
        );
        if delta.length() <= 0.45 {
            ex.hero_move_target.0 = None;
        } else {
            move_vec = delta.normalize();
        }
    }
    if had_move_target && ex.hero_move_target.0.is_none() && ex.demo_session.is_active {
        let ctrl = ex.demo_session.controlled_slot;
        ex.demo_session.slot_move_targets.remove(&ctrl);
        ex.outgoing
            .0
            .push(ClientLobbyMessage::DemoCommand(
                moba_shared::DemoCommand::SetSlotMoveTarget {
                    slot_index: ctrl,
                    target: None,
                },
            ));
    }

    let mut aim_ray_origin = Vec3::ZERO;
    let mut aim_ray_dir = Vec3::NEG_Z;
    let mut has_aim_ray = false;

    if let (Ok(window), Ok((camera, camera_tf))) = (window_query.single(), camera_query.single()) {
        if let Some(cursor_pos) = window.cursor_position() {
            if let Ok(ray) = camera.viewport_to_world(camera_tf, cursor_pos) {
                aim_ray_origin = ray.origin;
                aim_ray_dir = *ray.direction;
                has_aim_ray = true;
            }
        }
    }

    let client_muzzle_world_pos = match (muzzle_query.single(), ex.soldier_root_query.single()) {
        (Ok(muzzle_gtf), Ok(root_gtf)) => {
            let offset = muzzle_gtf.translation() - root_gtf.translation();
            if offset.length_squared() <= 16.0 {
                Some(offset)
            } else {
                None
            }
        }
        _ => None,
    };

    let over_hero_hud = ex.hero_hud_rel_q.single().is_ok_and(|rel| {
        rel.normalized
            .is_some_and(|p| (-0.5..=0.5).contains(&p.x) && (-0.5..=0.5).contains(&p.y))
    });
    let ui_blocks_pointer = shop_ui.is_open
        || settings_ui.is_open
        || shop_ui.is_pointer_over_hud_ui
        || over_hero_hud
        || shop_ui.pending_sell_slot.is_some()
        || shop_ui.is_dragging_item
        || shop_ui.suppress_world_click_this_frame
        || camera_control.is_pointer_over_minimap
        || camera_control.is_dragging_minimap
        || ex.demo_session.is_pointer_over_panel;

    let alt_held = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);
    let hero_action_taken = wasd_pressed
        || keyboard.just_pressed(KeyCode::Space)
        || keyboard.just_pressed(KeyCode::KeyR)
        || keyboard.just_pressed(KeyCode::KeyE)
        || keyboard.just_pressed(KeyCode::KeyF)
        || (!alt_held
            && !ui_blocks_pointer
            && mouse_button.just_pressed(MouseButton::Left));
    if hero_action_taken && !shop_ui.is_open && !settings_ui.is_open {
        ex.courier_ctrl.selected = false;
        if *ex.inspected == InspectedUnit::OwnCourier {
            *ex.inspected = InspectedUnit::OwnHero;
        }
    }
    let cmd = ClientInputCommand {
        move_input: move_vec,
        shift_held: keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight),
        toggle_crouch_just_pressed: keyboard.just_pressed(KeyCode::ControlLeft)
            || keyboard.just_pressed(KeyCode::ControlRight),
        reload_just_pressed: keyboard.just_pressed(KeyCode::KeyR),
        grenade_just_pressed: ex.grenade_preview.confirm_throw_this_frame,
        space_just_pressed: keyboard.just_pressed(KeyCode::Space),
        space_held: keyboard.pressed(KeyCode::Space),
        vertical_aim_held: !shop_ui.is_open
            && !settings_ui.is_open
            && !shop_ui.is_dragging_item
            && vertical_aim_key.binding.pressed(&keyboard, &mouse_button),
        switch_weapon_just_pressed: keyboard.just_pressed(KeyCode::KeyE),
        fire_just_pressed: !alt_held
            && !ui_blocks_pointer
            && !ex.teleport_preview.active
            && !ex.teleport_preview.suppress_fire_this_frame
            && !ex.teleport_preview.wait_left_release_after_confirm
            && !ex.grenade_preview.active
            && !ex.grenade_preview.suppress_fire_this_frame
            && !ex.grenade_preview.wait_left_release_after_confirm
            && mouse_button.just_pressed(MouseButton::Left),
        fire_held: !alt_held
            && !ui_blocks_pointer
            && !ex.teleport_preview.active
            && !ex.teleport_preview.suppress_fire_this_frame
            && !ex.teleport_preview.wait_left_release_after_confirm
            && !ex.grenade_preview.active
            && !ex.grenade_preview.suppress_fire_this_frame
            && !ex.grenade_preview.wait_left_release_after_confirm
            && mouse_button.pressed(MouseButton::Left),
        aim_ray_origin,
        aim_ray_dir,
        has_aim_ray,
        client_muzzle_world_pos,
    };

    if cmd.toggle_crouch_just_pressed {
        ex.prediction.base_stance = if ex.prediction.base_stance == Stance::Crouch {
            Stance::Run
        } else {
            Stance::Crouch
        };
    }
    ex.prediction.effective_stance = if cmd.shift_held {
        Stance::Walk
    } else {
        ex.prediction.base_stance
    };

    if cmd.fire_just_pressed && ex.hero_hud.0.ammo_in_mag == 0 {
        ex.audio_q.0.push(ClientAudioEvent::EmptyGunClick);
    }
    if cmd.grenade_just_pressed && ex.hero_hud.0.grenade_charges == 0 {
        ex.audio_q.0.push(ClientAudioEvent::EmptyGrenadeClick);
    }

    if let Some(ref mut existing) = ex.prediction.latest_input {
        existing.accumulate_from(cmd);
    } else {
        ex.prediction.latest_input = Some(cmd);
    }
    ex.teleport_preview.suppress_fire_this_frame = false;
    ex.grenade_preview.confirm_throw_this_frame = false;
    ex.grenade_preview.suppress_fire_this_frame = false;
    shop_ui.suppress_world_click_this_frame = false;
    if !mouse_button.pressed(MouseButton::Left) {
        ex.teleport_preview.wait_left_release_after_confirm = false;
        ex.grenade_preview.wait_left_release_after_confirm = false;
    }
}

/// ارسال فوری اکشن‌های لحظه‌ای بازیکن (شلیک، نارنجک، پرش، ریلود، تعویض سلاح، نشستن)
/// در همان فریم فشرده‌شدن کلید، بدون انتظار تا تیک بعدی FixedUpdate (کاهش تاخیر ورودی تا ۱۶ms)
fn client_urgent_input_flush_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    mut net: ResMut<ClientNetwork>,
    spectator: Res<ClientSpectatorState>,
    mut prediction: ResMut<ClientPhysicsPredictionState>,
    mut last_urgent_send_secs: Local<f32>,
    mut scratch_buf: Local<Vec<u8>>,
) {
    if !config.performance.immediate_action_input_flush_enabled || spectator.is_spectator {
        return;
    }
    if !net.client.is_connected() {
        return;
    }
    let Some(ref mut cmd) = prediction.latest_input else {
        return;
    };
    if !cmd.has_urgent_action() {
        return;
    }
    let now = time.elapsed_secs();
    let min_interval_secs = config.performance.immediate_input_min_interval_ms * 0.001;
    if now - *last_urgent_send_secs < min_interval_secs {
        return;
    }
    scratch_buf.clear();
    bincode::serialize_into(&mut *scratch_buf, cmd)
        .expect("خطای بحرانی کلاینت: سریالایز کردن ورودی فوری شکست خورد");
    let net = &mut *net;
    net.client
        .send_message(CHANNEL_UNRELIABLE_STATE, scratch_buf.as_slice().to_vec());
    let _ = net.transport.send_packets(&mut net.client);
    cmd.consume_just_pressed();
    *last_urgent_send_secs = now;
}

fn client_flush_input_to_server_system(
    mut net: ResMut<ClientNetwork>,
    spectator: Res<ClientSpectatorState>,
    mut prediction: ResMut<ClientPhysicsPredictionState>,
    mut scratch_buf: Local<Vec<u8>>,
) {
    let net = &mut *net;
    if net.client.is_connected() && !spectator.is_spectator {
        if let Some(ref mut cmd) = prediction.latest_input {
            scratch_buf.clear();
            bincode::serialize_into(&mut *scratch_buf, cmd)
                .expect("خطای بحرانی کلاینت: سریالایز کردن ورودی شکست خورد");
            net.client
                .send_message(CHANNEL_UNRELIABLE_STATE, scratch_buf.as_slice().to_vec());
            cmd.consume_just_pressed();
        }
    }
    let _ = net.transport.send_packets(&mut net.client);
}

#[derive(Resource, Default)]
struct WeatherLightningFlashState {
    remaining_secs: f32,
    total_secs: f32,
    intensity: f32,
}

#[derive(SystemParam)]
struct TurretFxResources<'w, 's> {
    weather_flash: ResMut<'w, WeatherLightningFlashState>,
    shared_fx: Res<'w, SharedFxAssets>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    audio_q: ResMut<'w, AudioEventQueue>,
    vfx_q: ResMut<'w, VfxEventQueue>,
    grenade_body_mats: ResMut<'w, Assets<vfx_client::GrenadeBodyMaterial>>,
    grenade_aura_mats: ResMut<'w, Assets<vfx_client::GrenadeAuraMaterial>>,
    aura_sync: ResMut<'w, vfx_client::TacticalAuraSyncState>,
    boss_roar_q: ResMut<'w, PendingBossRoarQueue>,
    turret_gun_q: Query<'w, 's, &'static mut TurretGunBone>,
    turret_muzzle_q: Query<'w, 's, (&'static TurretMuzzlePoint, &'static GlobalTransform)>,
    camera_q: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MobaCamera>>,
    camera_ctrl: Res<'w, CameraControlState>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    next_screen: ResMut<'w, NextState<AppScreenState>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn client_receive_snapshot_and_sync_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    mut net: ResMut<ClientNetwork>,
    mut render_state: ResMut<ClientRenderState>,
    mut prediction: ResMut<ClientPhysicsPredictionState>,
    mut shake: ResMut<CameraShake>,
    mut hud_sync: SnapshotHudSyncParams,
    mut fow: Option<ResMut<FogOfWarState>>,
    mut soldier_visual_query: Query<
        &mut Transform,
        (
            With<SoldierMarker>,
            Without<PhysicsSoldier>,
            Without<NetworkBulletVisual>,
            Without<NetworkGrenadeVisual>,
        ),
    >,
    soldier_physics_query: Query<
        &mut Transform,
        (
            With<PhysicsSoldier>,
            Without<SoldierMarker>,
            Without<NetworkBulletVisual>,
            Without<NetworkGrenadeVisual>,
        ),
    >,
    mut bullet_query: Query<
        (Entity, &mut NetworkBulletVisual, &mut Transform, &mut Visibility),
        (
            Without<SoldierMarker>,
            Without<PhysicsSoldier>,
            Without<NetworkGrenadeVisual>,
        ),
    >,
    mut grenade_query: Query<
        (Entity, &mut NetworkGrenadeVisual, &mut Transform, &mut Velocity),
        (
            Without<SoldierMarker>,
            Without<PhysicsSoldier>,
            Without<NetworkBulletVisual>,
        ),
    >,
    mut target_query: Query<(Entity, &mut VisualTarget)>,
    mut fx_res: TurretFxResources,
) {
    let delta = time.delta();
    let net = &mut *net;

    net.client.update(delta);
    if let Err(e) = net.transport.update(delta, &mut net.client) {
        error!("خطای ترنسپورت Renet در کلاینت: {}", e);
        net.client.disconnect();
        fx_res.next_screen.set(AppScreenState::PreGame);
        return;
    }

    let mut latest_snapshot: Option<ServerWorldSnapshot> = None;
    let mut all_fx_events: Vec<GameplayFxEvent> = Vec::new();
    let max_continuous_tick_gap = (config.network.server_tick_rate_hz.round() as u64).max(1);

    if net.client.is_connected() {
        while let Some(message) = net.client.receive_message(CHANNEL_RELIABLE_FX) {
            let mut batch: Vec<GameplayFxEvent> = bincode::deserialize(&message)
                .expect("خطای بحرانی کلاینت: پکت رویدادهای FX نامعتبر است");
            all_fx_events.append(&mut batch);
        }

        while let Some(message) = net.client.receive_message(CHANNEL_UNRELIABLE_STATE) {
            let snap: ServerWorldSnapshot = bincode::deserialize(&message)
                .expect("خطای بحرانی کلاینت: پکت Snapshot دریافتی از سرور نامعتبر است");
            if hud_sync.spectator.is_spectator {
                hud_sync.telemetry.tick_gaps_window.clear();
                hud_sync.telemetry.packet_loss_in_pct = 0.0;
                hud_sync.telemetry.last_server_tick = None;
            } else {
                if let Some(prev_tick) = hud_sync.telemetry.last_server_tick {
                    if snap.tick > prev_tick {
                        let gap = snap.tick - prev_tick;
                        if gap <= max_continuous_tick_gap {
                            hud_sync.telemetry.tick_gaps_window.push(gap);
                        }
                        hud_sync.telemetry.last_server_tick = Some(snap.tick);
                    }
                } else {
                    hud_sync.telemetry.last_server_tick = Some(snap.tick);
                }
            }
            latest_snapshot = Some(snap);
        }
    }

    let received_snap_this_frame = latest_snapshot.is_some();
    if let Some(snap) = latest_snapshot {
        render_state.soldier_pos = snap.soldier_pos;
        render_state.soldier_facing_dir = snap.soldier_facing_dir;
        render_state.aim_world_dir = snap.aim_world_dir;
        render_state.aim_hit_pos = snap.aim_hit_pos;
        render_state.laser_hit_pos = snap.laser_hit_pos;
        render_state.aim_locked_on_enemy = snap.aim_locked_on_enemy;
        render_state.hovered_creep_id = snap.hovered_creep_id;
        render_state.hovered_turret_index = snap.hovered_turret_index;
        render_state.hovered_barracks_index = snap.hovered_barracks_index;
        render_state.hovered_ancient_index = snap.hovered_ancient_index;
        render_state.current_locomotion = snap.current_locomotion;
        render_state.upper_action = snap.upper_action;
        render_state.traversal_active = snap.traversal_active;
        render_state.traversal_anim_name = snap.traversal_anim_name;
        render_state.traversal_duration = snap.traversal_duration;
        render_state.swing_pulley_pos = snap.swing_pulley_pos;
        render_state.swing_throw_progress = snap.swing_throw_progress;
        render_state.toxic_pools = snap.toxic_pools;
        render_state.grenade_zones = snap.grenade_zones;
        render_state.electric_beams = snap.electric_beams;
        render_state.is_dead = snap.is_dead;
        render_state.death_anim_name = snap.death_anim_name;
        render_state.in_water = snap.in_water;
        hud_sync.hero_hud.0 = snap.hero.clone();
        hud_sync.remote_players.0 = snap.other_players.clone();
        hud_sync.creeps.0 = snap.creeps.clone();
        hud_sync.couriers.0 = snap.couriers.clone();
        hud_sync.top_bar.match_elapsed_secs = snap.match_elapsed_secs;
        hud_sync.top_bar.current_weather = Some(snap.current_weather);
        hud_sync.top_bar.dawn_total_kills = snap.dawn_total_kills;
        hud_sync.top_bar.dusk_total_kills = snap.dusk_total_kills;
        hud_sync.top_bar.heroes = snap.top_bar_heroes.clone();
        hud_sync.scoreboard.0 = snap.scoreboard_heroes.clone();
        hud_sync.turrets.0 = snap.turrets.clone();
        hud_sync.barracks.0 = snap.barracks.clone();
        hud_sync.ancients.0 = snap.ancients.clone();
        hud_sync.active_teleports.0 = snap.active_teleports.clone();
        render_state.is_reincarnating = snap.hero.is_reincarnating;
        render_state.simorgh_feather_drop = snap.simorgh_feather_drop.clone();
        hud_sync.match_result.0 = snap.winning_team;
        for msg in snap.recent_chat {
            if hud_sync.chat_state.seen_ids.insert(msg.id) {
                hud_sync.chat_state.messages.push(ClientChatItem {
                    entry: msg,
                    fade_remaining: config.chat.message_fade_secs,
                });
                let max_vis = config.chat.max_visible_messages;
                if hud_sync.chat_state.messages.len() > max_vis {
                    let drain_n = hud_sync.chat_state.messages.len() - max_vis;
                    hud_sync.chat_state.messages.drain(0..drain_n);
                }
                hud_sync.chat_state.dirty = true;
            }
        }
        let minimap_ent_opt = hud_sync.minimap_root_q.single().ok();
        for pg in snap.recent_pings {
            if hud_sync.ping_state.seen_ids.insert(pg.id) {
                fx_res.audio_q.0.push(ClientAudioEvent::TeamPing);
                spawn_team_ping_visuals(
                    &mut commands,
                    &config,
                    &mut fx_res.meshes,
                    &mut fx_res.materials,
                    minimap_ent_opt,
                    pg.world_pos,
                    &pg.sender_name,
                );
            }
        }
        if let Some(ref spec_pb) = snap.spectator_state {
            hud_sync.spectator.is_spectator = true;
            if hud_sync.spectator.last_fog_mode != Some(spec_pb.fog_mode) {
                if let Some(ref mut fow_state) = fow {
                    fow_state.shared.explored.fill(false);
                }
                hud_sync.spectator.last_fog_mode = Some(spec_pb.fog_mode);
            }
            hud_sync.spectator.playback = Some(spec_pb.clone());
        }
        if let Some(ref mut fow_state) = fow {
            if hud_sync.spectator.last_fog_mask != snap.fog_visible_mask {
                fow_state.shared.apply_visible_mask(&snap.fog_visible_mask);
                fow_state.target_dirty = true;
                hud_sync.spectator.last_fog_mask = snap.fog_visible_mask.clone();
            }
        }

        prediction.traversal_active = snap.traversal_active;
        prediction.is_dead = snap.is_dead;
        prediction.match_ended = snap.winning_team.is_some();
        prediction.is_paused = snap.pause.phase != PausePhase::Running;
        if let Some(h_idx) = config.heroes.iter().position(|h| h.id == snap.hero.hero_id) {
            prediction.hero_index = h_idx;
        }
        prediction.latest_hero_scale = snap.hero.hero_scale;
        prediction.latest_move_speed_multiplier = Some(snap.hero.move_speed / config.soldier.run_speed.max(0.1));
        prediction.latest_authoritative_feet_pos = Some(snap.soldier_pos);
        hud_sync.pause_state.0 = snap.pause.clone();
        if hud_sync.spectator.is_spectator {
            hud_sync.telemetry.tick_gaps_window.clear();
            hud_sync.telemetry.packet_loss_in_pct = 0.0;
            hud_sync.telemetry.last_server_tick = None;
        }

        // آشتی‌سازی فیزیکی در FixedUpdate (client_reconcile_fixed_system) انجام می‌شود تا نوسان 60Hz/128Hz رخ ندهد

        for (entity, mut v_target) in &mut target_query {
            let s_target = &snap.targets[v_target.index];
            let was_dead = v_target.is_dead;
            v_target.hp = s_target.hp;
            v_target.max_hp = s_target.max_hp;
            v_target.hit_flash_timer = s_target.hit_flash_timer;
            v_target.is_dead = s_target.is_dead;
            v_target.is_server_visible = s_target.is_visible;

            if !was_dead && s_target.is_dead {
                commands.entity(entity).insert(ColliderDisabled);
            } else if was_dead && !s_target.is_dead {
                commands.entity(entity).remove::<ColliderDisabled>();
            }
        }

        let bullet_map: HashMap<u64, _> = snap.bullets.iter().map(|b| (b.id, b)).collect();
        let mut seen_bullets = HashSet::new();

        for (entity, mut vis, mut tf, mut b_vis) in &mut bullet_query {
            if let Some(b_snap) = bullet_map.get(&vis.server_id) {
                let dir = b_snap.velocity.normalize_or_zero();
                if vis.visual_offset_blend > 0.0 {
                    vis.visual_offset_blend =
                        (vis.visual_offset_blend - time.delta_secs() * 14.0).max(0.0);
                }
                vis.velocity = b_snap.velocity;
                tf.translation = b_snap.translation + vis.visual_offset * vis.visual_offset_blend;
                tf.rotation = if matches!(
                    b_snap.vfx_source,
                    BulletVfxSource::Hero {
                        weapon_kind: WeaponKind::SpinningBlade,
                        ..
                    }
                ) {
                    Quat::from_rotation_y(time.elapsed_secs() * 32.0 + b_snap.id as f32)
                } else {
                    Quat::from_rotation_arc(Vec3::Y, dir)
                };
                tf.scale = Vec3::splat(b_snap.scale_mult.max(0.25));
                if b_snap.magnetic_charge_ratio > 0.0 {
                    if let Some(mat_h) = hud_sync
                        .bullet_vfx_registry
                        .graviton_charged_material(b_snap.magnetic_charge_ratio)
                    {
                        commands.entity(entity).insert(MeshMaterial3d(mat_h));
                    }
                }
                *b_vis = Visibility::Visible;
                seen_bullets.insert(vis.server_id);
            } else {
                safe_despawn(&mut commands, entity);
            }
        }

        let live_muzzle_opt = hud_sync.muzzle_query.single().ok().map(|gtf| gtf.translation());
        for b_snap in &snap.bullets {
            if !seen_bullets.contains(&b_snap.id) {
                let dir = b_snap.velocity.normalize_or_zero();
                let rot = if matches!(
                    b_snap.vfx_source,
                    BulletVfxSource::Hero {
                        weapon_kind: WeaponKind::SpinningBlade,
                        ..
                    }
                ) {
                    Quat::from_rotation_y(time.elapsed_secs() * 32.0 + b_snap.id as f32)
                } else if matches!(
                    b_snap.vfx_source,
                    BulletVfxSource::Hero {
                        weapon_kind: WeaponKind::FractureBoulder,
                        ..
                    }
                ) {
                    let t_spin = time.elapsed_secs() * 9.5 + b_snap.id as f32;
                    Quat::from_euler(EulerRot::XYZ, t_spin, t_spin * 0.7, t_spin * 0.4)
                } else {
                    Quat::from_rotation_arc(Vec3::Y, dir)
                };
                let (vis_off, vis_blend) = if let Some(muzzle) = live_muzzle_opt {
                    let diff = muzzle - b_snap.translation;
                    if diff.length_squared() <= 5.0 * 5.0 {
                        (diff, 1.0)
                    } else {
                        (Vec3::ZERO, 0.0)
                    }
                } else {
                    (Vec3::ZERO, 0.0)
                };
                let spawned_b = hud_sync.bullet_vfx_registry.spawn_bullet_entity(
                    &mut commands,
                    &b_snap.vfx_source,
                    Transform {
                        translation: b_snap.translation + vis_off * vis_blend,
                        rotation: rot,
                        scale: Vec3::splat(b_snap.scale_mult.max(0.25)),
                    },
                    NetworkBulletVisual {
                        server_id: b_snap.id,
                        velocity: b_snap.velocity,
                        visual_offset: vis_off,
                        visual_offset_blend: vis_blend,
                    },
                );
                if b_snap.magnetic_charge_ratio > 0.0 {
                    if let Some(mat_h) = hud_sync
                        .bullet_vfx_registry
                        .graviton_charged_material(b_snap.magnetic_charge_ratio)
                    {
                        commands.entity(spawned_b).insert(MeshMaterial3d(mat_h));
                    }
                }
            }
        }

        let grenade_map: HashMap<u64, _> = snap.grenades.iter().map(|g| (g.id, g)).collect();
        let mut seen_grenades = HashSet::new();

        for (entity, mut vis, mut tf, mut vel) in &mut grenade_query {
            if let Some(g_snap) = grenade_map.get(&vis.server_id) {
                tf.translation = g_snap.translation;
                tf.rotation = g_snap.rotation;
                tf.scale = Vec3::splat(g_snap.visual_scale);
                vel.linear = g_snap.linear_velocity;
                vel.angular = g_snap.angular_velocity;
                vis.hits_remaining = g_snap.hits_remaining;
                vis.max_hits = g_snap.max_hits;
                vis.visual_scale = g_snap.visual_scale;
                let dmg_ratio = if g_snap.max_hits > 0 {
                    (g_snap.max_hits.saturating_sub(g_snap.hits_remaining) as f32)
                        / (g_snap.max_hits as f32)
                } else {
                    0.0
                };
                if let Some(mut body_mat) = fx_res.grenade_body_mats.get_mut(&vis.body_mat) {
                    body_mat.uniforms.params.z = dmg_ratio;
                }
                if let Some(mut aura_mat) = fx_res.grenade_aura_mats.get_mut(&vis.aura_mat) {
                    aura_mat.uniforms.params.z = dmg_ratio;
                }
                seen_grenades.insert(vis.server_id);
            } else {
                safe_despawn(&mut commands, entity);
            }
        }

        for g_snap in &snap.grenades {
            if !seen_grenades.contains(&g_snap.id) {
                let led_rgb = vfx_client::grenade_effect_color_rgb(&config, g_snap.kind);
                let r = config.physics.grenade_collider_radius;
                let body_mat = fx_res.grenade_body_mats.add(vfx_client::GrenadeBodyMaterial {
                    uniforms: vfx_client::GrenadeBodyUniforms {
                        effect_color: Vec4::new(led_rgb.0, led_rgb.1, led_rgb.2, 1.0),
                        params: Vec4::new(time.elapsed_secs(), 22.0, 0.0, 0.0),
                    },
                });
                let aura_mat = fx_res.grenade_aura_mats.add(vfx_client::GrenadeAuraMaterial {
                    uniforms: vfx_client::GrenadeBodyUniforms {
                        effect_color: Vec4::new(led_rgb.0, led_rgb.1, led_rgb.2, 1.0),
                        params: Vec4::new(time.elapsed_secs(), 22.0, 0.0, 1.0),
                    },
                });
                let led_mat = fx_res.materials.add(StandardMaterial {
                    base_color: Color::srgb(led_rgb.0, led_rgb.1, led_rgb.2),
                    emissive: LinearRgba::new(led_rgb.0 * 24.0, led_rgb.1 * 24.0, led_rgb.2 * 24.0, 1.0),
                    unlit: true,
                    ..default()
                });
                let mut g_bundle = grenade_physics_bundle(
                    &config,
                    g_snap.id,
                    g_snap.kind,
                    0,
                    g_snap.owner_team,
                    1.5,
                    0.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    g_snap.max_hits,
                    r * g_snap.visual_scale,
                    g_snap.visual_scale,
                    0.0,
                    g_snap.translation,
                    g_snap.rotation,
                    g_snap.linear_velocity,
                    g_snap.angular_velocity,
                );
                g_bundle.6.scale = Vec3::splat(g_snap.visual_scale);
                commands
                    .spawn((
                        Mesh3d(fx_res.shared_fx.grenade_mesh.clone()),
                        MeshMaterial3d(body_mat.clone()),
                        NetworkGrenadeVisual {
                            server_id: g_snap.id,
                            kind: g_snap.kind,
                            spawn_time: time.elapsed_secs(),
                            hits_remaining: g_snap.hits_remaining,
                            max_hits: g_snap.max_hits,
                            effect_rgb: led_rgb,
                            visual_scale: g_snap.visual_scale,
                            body_mat,
                            aura_mat: aura_mat.clone(),
                            trail_accum: 0.0,
                            pulse_accum: 0.14,
                        },
                        g_bundle,
                    ))
                    .with_children(|g| {
                        // Additive HDR pulsing energy halo shell around the grenade
                        g.spawn((
                            Mesh3d(fx_res.shared_fx.grenade_mesh.clone()),
                            MeshMaterial3d(aura_mat),
                            Transform::from_scale(Vec3::splat(1.65)),
                            NotShadowCaster,
                        ));
                        g.spawn((
                            GrenadeBlinkLed {
                                mat: led_mat.clone(),
                                color_rgb: led_rgb,
                                was_on: false,
                            },
                            Mesh3d(fx_res.shared_fx.grenade_led_mesh.clone()),
                            MeshMaterial3d(led_mat),
                            Transform::from_xyz(0.0, r * 0.95, 0.0).with_scale(Vec3::splat(1.35)),
                            PointLight {
                                color: Color::srgb(led_rgb.0, led_rgb.1, led_rgb.2),
                                intensity: 320_000.0,
                                range: 9.5,
                                shadow_maps_enabled: false,
                                ..default()
                            },
                            NotShadowCaster,
                        ));
                    });
            }
        }
    }

    let fx_live_muzzle = hud_sync.muzzle_query.single().ok().map(|gtf| gtf.translation());
    for fx in all_fx_events {
        if let GameplayFxEvent::HeroKillFeed {
            killer_hero_id,
            killer_name,
            killer_team,
            victim_hero_id,
            victim_name,
            victim_team,
            rewards,
        } = fx
        {
            hud_sync.kill_feed.0.push(HeroKillFeedItem {
                killer_hero_id,
                killer_name,
                killer_team,
                victim_hero_id,
                victim_name,
                victim_team,
                rewards,
                timer: 8.5,
            });
            if hud_sync.kill_feed.0.len() > 4 {
                hud_sync.kill_feed.0.remove(0);
            }
            continue;
        }
        let cam_focus_pos = fx_res
            .camera_ctrl
            .free_look_target
            .unwrap_or(render_state.soldier_pos);
        let cam_view_opt = fx_res
            .camera_q
            .single()
            .ok()
            .zip(fx_res.windows.single().ok())
            .map(|((cam, cam_gt), win)| (cam, cam_gt, Vec2::new(win.width(), win.height())));
        spawn_fx_from_server_event(
            &mut commands,
            &config,
            &mut render_state,
            &mut shake,
            &fx_res.shared_fx,
            &mut fx_res.audio_q,
            &mut fx_res.vfx_q,
            &mut fx_res.weather_flash,
            &mut fx_res.turret_gun_q,
            &fx_res.turret_muzzle_q,
            fx_live_muzzle,
            cam_focus_pos,
            cam_view_opt,
            fx,
            &mut fx_res.aura_sync,
            &mut fx_res.boss_roar_q,
        );
    }

    if !received_snap_this_frame {
        let spec_paused = hud_sync
            .spectator
            .playback
            .as_ref()
            .is_some_and(|p| p.is_paused);
        let speed_mult = if hud_sync.spectator.is_spectator {
            hud_sync
                .spectator
                .playback
                .as_ref()
                .map(|p| p.playback_speed)
                .unwrap_or(1.0)
        } else {
            1.0
        };
        if !spec_paused && hud_sync.pause_state.0.phase == PausePhase::Running {
            let dt = time.delta_secs().min(0.05) * speed_mult;
            for (_, vis, mut tf, _) in &mut bullet_query {
                tf.translation += vis.velocity * dt;
            }
        }
    }

    if let (Ok(soldier_phys_tf), Ok(mut soldier_vis_tf)) = (
        soldier_physics_query.single(),
        soldier_visual_query.single_mut(),
    ) {
        let hero_scale = hud_sync.hero_hud.0.hero_scale;
        let target_feet_pos = Vec3::new(
            soldier_phys_tf.translation.x,
            soldier_phys_tf.translation.y - config.physics.soldier_capsule_center_y * hero_scale,
            soldier_phys_tf.translation.z,
        );
        let interp_pos = if hud_sync.fixed_history.initialized {
            if hud_sync.fixed_history.curr_feet.distance(target_feet_pos)
                > config.physics.position_reconcile_snap_dist
            {
                hud_sync.fixed_history.prev_feet = target_feet_pos;
                hud_sync.fixed_history.curr_feet = target_feet_pos;
                target_feet_pos
            } else {
                let alpha = hud_sync.fixed_time.overstep_fraction();
                hud_sync
                    .fixed_history
                    .prev_feet
                    .lerp(hud_sync.fixed_history.curr_feet, alpha)
            }
        } else {
            target_feet_pos
        };
        let y_alpha = (1.0 - (-22.0 * time.delta_secs()).exp()).clamp(0.0, 1.0);
        let smooth_y = soldier_vis_tf.translation.y.lerp(interp_pos.y, y_alpha);
        let smoothed_pos = Vec3::new(interp_pos.x, smooth_y, interp_pos.z);
        render_state.soldier_pos = smoothed_pos;
        soldier_vis_tf.translation = smoothed_pos;
        orient_soldier_towards(
            &mut soldier_vis_tf,
            render_state.soldier_facing_dir,
            config.physics.orient_min_dir_sq,
        );
    }
}

fn spawn_fx_from_server_event(
    commands: &mut Commands,
    config: &GameConfig,
    render_state: &mut ClientRenderState,
    shake: &mut CameraShake,
    shared_fx: &SharedFxAssets,
    audio_q: &mut AudioEventQueue,
    vfx_q: &mut VfxEventQueue,
    weather_flash: &mut WeatherLightningFlashState,
    turret_gun_q: &mut Query<&mut TurretGunBone>,
    turret_muzzle_q: &Query<(&TurretMuzzlePoint, &GlobalTransform)>,
    live_muzzle_opt: Option<Vec3>,
    cam_focus_pos: Vec3,
    cam_view_opt: Option<(&Camera, &GlobalTransform, Vec2)>,
    event: GameplayFxEvent,
    aura_sync: &mut vfx_client::TacticalAuraSyncState,
    boss_roar_q: &mut PendingBossRoarQueue,
) {
    let is_in_camera_frame = |world_pos: Vec3| -> bool {
        if let Some((cam, cam_gt, win_sz)) = cam_view_opt {
            if let Ok(vp) = cam.world_to_viewport(cam_gt, world_pos) {
                return vp.x >= -24.0
                    && vp.x <= win_sz.x + 24.0
                    && vp.y >= -24.0
                    && vp.y <= win_sz.y + 24.0;
            }
            return false;
        }
        Vec2::new(world_pos.x - cam_focus_pos.x, world_pos.z - cam_focus_pos.z).length() <= 24.0
    };
    match event {
        GameplayFxEvent::ShotFired {
            muzzle_pos,
            shot_dir,
            source,
            trauma_add,
            trauma_max,
        } => {
            let muzzle_pos = match live_muzzle_opt {
                Some(lm) if (lm - muzzle_pos).length_squared() <= 5.0 * 5.0 => lm,
                _ => muzzle_pos,
            };
            let vfx_source = match &source {
                moba_shared::ShotAudioSource::Hero {
                    hero_id,
                    weapon_kind,
                } => BulletVfxSource::Hero {
                    hero_id: hero_id.clone(),
                    weapon_kind: *weapon_kind,
                },
                moba_shared::ShotAudioSource::Creep => BulletVfxSource::Creep,
            };
            vfx_q.0.push(ClientVfxEvent::MuzzleSmoke {
                pos: muzzle_pos,
                dir: shot_dir,
                vfx_source,
            });
            audio_q.0.push(ClientAudioEvent::ShotFired {
                pos: muzzle_pos,
                source,
            });

            let right_dir = shot_dir.cross(Vec3::Y).normalize_or_zero();
            let r1 = render_state.next_fx_rand();
            let r2 = render_state.next_fx_rand();
            let rx = render_state.next_fx_rand();
            let ry = render_state.next_fx_rand();
            let rz = render_state.next_fx_rand();

            let shell_pos = muzzle_pos - shot_dir * 0.25;
            let shell_lin_vel =
                right_dir * (2.2 + r1 * 1.5) + Vec3::Y * (2.4 + r2 * 1.2) - shot_dir * 0.6;
            let shell_ang_vel = Vec3::new(rx * 18.0, ry * 18.0, rz * 18.0);

            // پوکه فیزیکی فقط نزدیک قاب دوربین اسپاون شود تا در ۵v۵ فشار بی‌مورد به CPU/فیزیک نیاید
            if Vec2::new(muzzle_pos.x - cam_focus_pos.x, muzzle_pos.z - cam_focus_pos.z).length_squared()
                <= 42.0 * 42.0
            {
                commands.spawn((
                    Mesh3d(shared_fx.shell_mesh.clone()),
                    MeshMaterial3d(shared_fx.shell_mat.clone()),
                    shell_casing_physics_bundle(config, shell_pos, shell_lin_vel, shell_ang_vel),
                    NotShadowCaster,
                ));
            }

            // لرزش دوربین هنگام تیراندازی غیرفعال است (فقط انیمیشن Roar اژدها مجاز به لرزاندن دوربین است)
            let _ = (trauma_add, trauma_max);
        }
        GameplayFxEvent::BulletTrailSegment {
            start,
            end,
            vfx_source,
        } => {
            vfx_q.0.push(ClientVfxEvent::MagneticTrail {
                start,
                end,
                vfx_source,
            });
        }
        GameplayFxEvent::BulletImpact {
            impact_pos,
            bullet_dir,
            surface,
            target_destroyed,
            trauma_add,
            trauma_max,
            vfx_source,
        } => {
            audio_q.0.push(ClientAudioEvent::BulletImpact {
                pos: impact_pos,
                surface,
                vfx_source: vfx_source.clone(),
            });
            vfx_q.0.push(ClientVfxEvent::BulletImpact {
                pos: impact_pos,
                bullet_dir,
                surface,
                vfx_source,
            });

            let _ = (target_destroyed, trauma_add, trauma_max);
        }
        GameplayFxEvent::GrenadeExploded {
            pos,
            aoe_radius,
            grenade_kind,
            in_water,
            water_y,
            trauma_add,
            trauma_max,
            weapon_source,
        } => {
            audio_q.0.push(ClientAudioEvent::GrenadeExploded {
                pos,
                grenade_kind,
                in_water,
                weapon_source: weapon_source.clone(),
            });
            vfx_q.0.push(ClientVfxEvent::GrenadeExploded {
                pos,
                aoe_radius,
                grenade_kind,
                in_water,
                water_y,
                weapon_source,
            });
            let _ = (trauma_add, trauma_max);
        }
        GameplayFxEvent::SlideDust { pos } => {
            let rx = render_state.next_fx_rand();
            let ry = render_state.next_fx_rand();
            let rz = render_state.next_fx_rand();
            let vel = Vec3::new((rx - 0.5) * 1.5, 0.8 + ry * 1.2, (rz - 0.5) * 1.5);

            commands.spawn((
                Mesh3d(shared_fx.dust_mesh.clone()),
                MeshMaterial3d(shared_fx.dust_mat.clone()),
                particle_physics_bundle(
                    config,
                    pos,
                    vel,
                    config.fx.slide_dust_lifetime_secs,
                    true,
                ),
                NotShadowCaster,
            ));
        }
        GameplayFxEvent::WaterSplash { pos, intensity } => {
            spawn_water_ripple_and_droplets(
                commands,
                config,
                render_state,
                shared_fx,
                pos + Vec3::Y * 0.03,
                intensity,
            );
            if intensity >= 1.35 {
                audio_q.0.push(ClientAudioEvent::WaterSubmerge { pos });
                vfx_q.0.push(ClientVfxEvent::WaterSplash { pos, intensity });
            }
        }
        GameplayFxEvent::HeroLeveledUp { pos, new_level: _ } => {
            audio_q.0.push(ClientAudioEvent::HeroLeveledUp);
            let dur = config.fx.level_up_vfx_duration_secs;
            let pillar_mat = shared_fx.level_up_pillar_mat.clone();
            commands.spawn((
                LevelUpVfx {
                    timer: Timer::from_seconds(dur, TimerMode::Once),
                    is_ring: false,
                },
                Mesh3d(shared_fx.level_up_pillar_mesh.clone()),
                MeshMaterial3d(pillar_mat.clone()),
                Transform::from_translation(pos + Vec3::Y * 3.4),
                PointLight {
                    color: Color::srgb(1.0, 0.85, 0.28),
                    intensity: 420_000.0,
                    range: 12.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                NotShadowCaster,
            ));
            commands.spawn((
                LevelUpVfx {
                    timer: Timer::from_seconds(dur, TimerMode::Once),
                    is_ring: true,
                },
                Mesh3d(shared_fx.level_up_ring_mesh.clone()),
                MeshMaterial3d(pillar_mat),
                Transform::from_translation(pos + Vec3::Y * 0.15),
                NotShadowCaster,
            ));

            let spark_mat = shared_fx.level_up_spark_mat.clone();
            let spark_mesh = shared_fx.level_up_spark_mesh.clone();
            for i in 0..config.fx.level_up_particle_count {
                let angle = (i as f32) * (std::f32::consts::TAU / config.fx.level_up_particle_count as f32);
                let r = 0.55 + render_state.next_fx_rand() * 0.55;
                let sp = pos + Vec3::new(angle.cos() * r, 0.25, angle.sin() * r);
                let vel = Vec3::new(angle.cos() * 1.4, 3.8 + render_state.next_fx_rand() * 2.5, angle.sin() * 1.4);
                commands.spawn((
                    Mesh3d(spark_mesh.clone()),
                    MeshMaterial3d(spark_mat.clone()),
                    particle_physics_bundle(config, sp, vel, dur * 0.85, true),
                    NotShadowCaster,
                ));
            }
        }
        GameplayFxEvent::HeroKillFeed { .. } => {}
        GameplayFxEvent::LastHitGold { pos, gold } => {
            audio_q.0.push(ClientAudioEvent::LastHitGold);
            let coin_mat = shared_fx.coin_mat.clone();
            let coin_mesh = shared_fx.coin_mesh.clone();
            for i in 0..config.fx.coin_burst_count {
                let angle = (i as f32) * (std::f32::consts::TAU / config.fx.coin_burst_count.max(1) as f32)
                    + render_state.next_fx_rand() * 0.4;
                let spd = 2.2 + render_state.next_fx_rand() * 2.0;
                let vel = Vec3::new(angle.cos() * spd, 3.6 + render_state.next_fx_rand() * 2.2, angle.sin() * spd);
                commands.spawn((
                    Mesh3d(coin_mesh.clone()),
                    MeshMaterial3d(coin_mat.clone()),
                    particle_physics_bundle(
                        config,
                        pos + Vec3::Y * 1.1,
                        vel,
                        config.fx.coin_lifetime_secs,
                        true,
                    ),
                    NotShadowCaster,
                ));
            }

            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos + Vec3::Y * 1.75,
                        timer: Timer::from_seconds(config.fx.floating_popup_duration_secs, TimerMode::Once),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(180),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        padding: UiRect::axes(px(7.0), px(3.0)),
                        border_radius: BorderRadius::all(px(5.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.12, 0.09, 0.02, 0.78)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new(format!("+{}g", gold)),
                        TextFont {
                            font_size: FontSize::Px(17.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.88, 0.22)),
                    ));
                });
        }
        GameplayFxEvent::TurretShotFired {
            turret_index,
            barrel_left,
            target_pos: _,
            shot_dir,
        } => {
            audio_q.0.push(ClientAudioEvent::TurretShotFired {
                pos: config.map.turrets[turret_index].model_transform.location_vec(),
            });
            let jitter = (render_state.next_fx_rand() - 0.5) * 2.0 * config.fx.turret_recoil_jitter_rad;
            for mut gun in turret_gun_q.iter_mut() {
                if gun.turret_index == turret_index {
                    gun.current_recoil = config.fx.turret_recoil_offset;
                    gun.recoil_jitter_z = jitter;
                }
            }
            let mut muzzle_world = None;
            for (m, gtf) in turret_muzzle_q.iter() {
                if m.turret_index == turret_index && m.is_left == barrel_left {
                    muzzle_world = Some(gtf.translation());
                    break;
                }
            }
            let flash_pos = muzzle_world.unwrap_or_else(|| {
                let t_def = &config.map.turrets[turret_index];
                t_def.model_transform.location_vec() + Vec3::Y * (t_def.height * 0.72)
            });
            vfx_q.0.push(ClientVfxEvent::MuzzleSmoke {
                pos: flash_pos,
                dir: shot_dir.normalize_or_zero(),
                vfx_source: BulletVfxSource::Turret,
            });
        }
        GameplayFxEvent::CreepDenied { pos } => {
            if is_in_camera_frame(pos) {
                audio_q.0.push(ClientAudioEvent::CreepDenied);
            }
            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos + Vec3::Y * 1.85,
                        timer: Timer::from_seconds(config.fx.floating_popup_duration_secs, TimerMode::Once),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(180),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(28.0),
                        height: px(28.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::srgb(0.35, 0.95, 1.0)),
                    BackgroundColor(Color::srgba(0.04, 0.14, 0.20, 0.88)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("!"),
                        TextFont {
                            font_size: FontSize::Px(19.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.45, 0.98, 1.0)),
                    ));
                });
        }
        GameplayFxEvent::TeleportStarted {
            slot_index,
            origin_pos,
            dest_pos,
        } => {
            audio_q.0.push(ClientAudioEvent::TeleportLoopStart {
                slot_index,
                origin_pos,
                dest_pos,
            });
        }
        GameplayFxEvent::TeleportCompleted {
            slot_index,
            origin_pos,
            dest_pos,
        } => {
            audio_q.0.push(ClientAudioEvent::TeleportLoopStop { slot_index });
            audio_q.0.push(ClientAudioEvent::TeleportCompleteOrigin { pos: origin_pos });
            audio_q.0.push(ClientAudioEvent::TeleportCompleteDest { pos: dest_pos });
        }
        GameplayFxEvent::TeleportCanceled {
            slot_index,
            origin_pos: _,
        } => {
            audio_q.0.push(ClientAudioEvent::TeleportLoopStop { slot_index });
        }
        GameplayFxEvent::ShadowBladeActivated { slot_index: _, pos } => {
            audio_q.0.push(ClientAudioEvent::ShadowBladeActivate { pos });
        }
        GameplayFxEvent::LightningStrike { intensity } => {
            weather_flash.remaining_secs = config.weather.lightning_flash_duration_secs;
            weather_flash.total_secs = config.weather.lightning_flash_duration_secs;
            weather_flash.intensity = intensity;
            audio_q.0.push(ClientAudioEvent::ThunderStrike {
                delay_secs: config.weather.thunder_sound_delay_secs,
                intensity,
            });
        }
        GameplayFxEvent::BossRoar {
            pos,
            ground_y,
            shockwave_radius,
            shockwave_duration_secs,
            air_wave_color_rgb,
            air_wave_alpha,
            dust_count,
            dust_color_rgb,
            dust_alpha,
            dust_speed_min,
            dust_speed_max,
            dust_lifetime_secs,
            shake_duration_secs,
            shake_intensity,
            sound_path,
            sound_volume,
        } => {
            shake.trauma = (shake.trauma + 0.65).min(1.0);
            shake.roar_remaining_secs = shake_duration_secs;
            shake.roar_total_secs = shake_duration_secs.max(0.05);
            shake.roar_intensity = shake_intensity;
            audio_q.0.push(ClientAudioEvent::BossRoar {
                sound_path,
                volume: sound_volume,
            });
            boss_roar_q.0.push(PendingBossRoarFx {
                pos,
                ground_y,
                shockwave_radius,
                shockwave_duration_secs,
                air_wave_color_rgb,
                air_wave_alpha,
                dust_count,
                dust_color_rgb,
                dust_alpha,
                dust_speed_min,
                dust_speed_max,
                dust_lifetime_secs,
            });
        }
        GameplayFxEvent::BossDeathSound {
            pos: _,
            sound_path,
            sound_volume,
        } => {
            audio_q.0.push(ClientAudioEvent::BossDeath {
                sound_path,
                volume: sound_volume,
            });
        }
        GameplayFxEvent::SimorghReincarnationStart {
            pos: _,
            sound_path,
            sound_volume,
        } => {
            audio_q.0.push(ClientAudioEvent::SimorghReincarnationStart {
                sound_path,
                volume: sound_volume,
            });
        }
        GameplayFxEvent::SimorghReincarnationRevive {
            pos: _,
            sound_path,
            sound_volume,
        } => {
            audio_q.0.push(ClientAudioEvent::SimorghReincarnationRevive {
                sound_path,
                volume: sound_volume,
            });
        }
        GameplayFxEvent::ShadowBladeEnded { slot_index: _, pos } => {
            audio_q.0.push(ClientAudioEvent::ShadowBladeEnd { pos });
        }
        GameplayFxEvent::StaminaDrainSplash { pos, dir } => {
            vfx_q.0.push(ClientVfxEvent::StaminaDrainSplash { pos, dir });
        }
        GameplayFxEvent::GrenadeIntercepted { pos, kind } => {
            vfx_q.0.push(ClientVfxEvent::GrenadeIntercepted {
                pos,
                grenade_kind: kind,
            });
            audio_q.0.push(ClientAudioEvent::GrenadeExploded {
                pos,
                grenade_kind: GrenadeKind::Smoke,
                in_water: false,
                weapon_source: None,
            });
        }
        GameplayFxEvent::CombatPopup {
            pos,
            text,
            color_rgb,
        } => {
            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos,
                        timer: Timer::from_seconds(
                            config.fx.floating_popup_duration_secs,
                            TimerMode::Once,
                        ),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(185),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        padding: UiRect::axes(px(7.0), px(3.0)),
                        border_radius: BorderRadius::all(px(5.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.12, 0.82)),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new(text),
                        TextFont {
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(Color::srgb(color_rgb.0, color_rgb.1, color_rgb.2)),
                    ));
                });
        }
        GameplayFxEvent::TacticalPulse {
            pos,
            radius,
            color_rgb,
            ability,
        } => {
            audio_q.0.push(ClientAudioEvent::ActiveItemActivate { pos, ability });
            aura_sync.pending_tactical_pulses.push((pos, radius, color_rgb));
        }
        GameplayFxEvent::DamageNumber {
            pos,
            amount,
            is_crit,
        } => {
            let jitter_x = (render_state.next_fx_rand() - 0.5) * 0.45;
            let jitter_z = (render_state.next_fx_rand() - 0.5) * 0.45;
            let label = if is_crit {
                format!("{:.0}!", amount.round())
            } else {
                format!("{:.0}", amount.round())
            };
            let (font_sz, text_col) = if is_crit {
                (16.0, Color::srgb(1.0, 0.16, 0.14))
            } else {
                (11.5, Color::srgba(0.96, 0.97, 1.0, 0.92))
            };
            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos + Vec3::new(jitter_x, 0.15, jitter_z),
                        timer: Timer::from_seconds(
                            if is_crit { 0.85 } else { 0.58 },
                            TimerMode::Once,
                        ),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(if is_crit { 190 } else { 175 }),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(font_sz),
                            ..default()
                        },
                        TextColor(text_col),
                    ));
                });
        }
        GameplayFxEvent::EvadeMiss { pos } => {
            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos,
                        timer: Timer::from_seconds(0.62, TimerMode::Once),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(180),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("miss"),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::srgba(0.95, 0.97, 1.0, 0.90)),
                    ));
                });
        }
        GameplayFxEvent::LifestealHeal {
            slot_index: _,
            pos,
            amount: _,
        } => {
            aura_sync.pending_lifesteal_heals.push(pos);
        }
        GameplayFxEvent::ReflectHitPulse { slot_index, pos: _ } => {
            aura_sync.pending_reflect_pulses.push(slot_index);
        }
        GameplayFxEvent::HealNumber {
            pos,
            amount,
            is_zone_tick,
            color_rgb,
        } => {
            let jitter_x = (render_state.next_fx_rand() - 0.5) * 0.42;
            let jitter_z = (render_state.next_fx_rand() - 0.5) * 0.42;
            let label = format!("+{:.0}", amount.round().max(1.0));
            let font_sz = if is_zone_tick { 12.0 } else { 14.5 };
            if !is_zone_tick {
                audio_q.0.push(ClientAudioEvent::DartAllyHeal { pos });
                aura_sync.pending_lifesteal_heals.push(pos - Vec3::Y * 1.1);
            }
            commands
                .spawn((
                    FloatingWorldPopup {
                        world_pos: pos + Vec3::new(jitter_x, 0.18, jitter_z),
                        timer: Timer::from_seconds(
                            if is_zone_tick { 0.62 } else { 0.78 },
                            TimerMode::Once,
                        ),
                    },
                    Pickable::IGNORE,
                    GlobalZIndex(182),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(font_sz),
                            ..default()
                        },
                        TextColor(Color::srgb(color_rgb.0, color_rgb.1, color_rgb.2)),
                    ));
                });
        }
    }
}

// -----------------------------------------------------------------------------
// واکنش بصری اهداف، لیزر، افکت‌ها، دوربین و پخش انیمیشن‌ها
// -----------------------------------------------------------------------------

fn target_visual_reaction_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    mut render_state: ResMut<ClientRenderState>,
    mut target_query: Query<(
        &mut Transform,
        &mut Visibility,
        Option<&MeshMaterial3d<StandardMaterial>>,
        &VisualTarget,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs();
    let lerp_speed = config.fx.target_recover_lerp_speed;

    for (mut tf, mut vis, mat_handle_opt, target) in &mut target_query {
        if target.is_dead || !target.is_server_visible {
            *vis = Visibility::Hidden;
            continue;
        }

        *vis = Visibility::Visible;
        if target.hit_flash_timer > 0.0 {
            let rx = render_state.next_fx_rand();
            let rz = render_state.next_fx_rand();
            let jitter = Vec3::new((rx - 0.5) * 0.08, 0.0, (rz - 0.5) * 0.08);
            tf.translation = target.base_pos + jitter;
            tf.scale = Vec3::new(1.06, 0.94, 1.06);

            if let Some(mat_handle) = mat_handle_opt {
                if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
                    mat.emissive = LinearRgba::new(6.0, 1.5, 0.5, 1.0);
                }
            }
        } else {
            tf.translation = tf.translation.lerp(target.base_pos, lerp_speed * dt);
            tf.scale = tf.scale.lerp(target.base_scale, lerp_speed * dt);

            if let Some(mat_handle) = mat_handle_opt {
                if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
                    let health_ratio = (target.hp / target.max_hp).clamp(0.0, 1.0);
                    mat.base_color = target
                        .base_color
                        .mix(&Color::srgb(0.25, 0.08, 0.08), 1.0 - health_ratio);
                    mat.emissive = LinearRgba::BLACK;
                }
            }
        }
    }
}

fn spawn_laser_and_reticle_visuals(
    commands: &mut Commands,
    config: &GameConfig,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let lc = &config.laser;
    let cyl_mesh = meshes.add(Cylinder::new(1.0, 1.0));

    let core_a = lc.core_color_rgba.3;
    let core_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            lc.core_color_rgba.0,
            lc.core_color_rgba.1,
            lc.core_color_rgba.2,
            core_a,
        ),
        emissive: LinearRgba::new(
            lc.core_color_rgba.0 * lc.emissive_strength * core_a,
            lc.core_color_rgba.1 * lc.emissive_strength * core_a * 0.5,
            lc.core_color_rgba.2 * lc.emissive_strength * core_a * 0.5,
            core_a,
        ),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    let glow_a = lc.glow_color_rgba.3;
    let glow_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            lc.glow_color_rgba.0,
            lc.glow_color_rgba.1,
            lc.glow_color_rgba.2,
            glow_a,
        ),
        emissive: LinearRgba::new(
            lc.glow_color_rgba.0 * lc.emissive_strength * glow_a,
            lc.glow_color_rgba.1 * lc.emissive_strength * glow_a,
            lc.glow_color_rgba.2 * lc.emissive_strength * glow_a,
            glow_a,
        ),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    let bead_a = lc.bead_alpha;
    let bead_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            lc.core_color_rgba.0,
            lc.core_color_rgba.1,
            lc.core_color_rgba.2,
            bead_a,
        ),
        emissive: LinearRgba::new(
            lc.core_color_rgba.0 * lc.emissive_strength * bead_a,
            lc.core_color_rgba.1 * lc.emissive_strength * bead_a * 0.5,
            lc.core_color_rgba.2 * lc.emissive_strength * bead_a * 0.5,
            bead_a,
        ),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    commands.spawn((
        LaserBeamCore,
        Mesh3d(cyl_mesh.clone()),
        MeshMaterial3d(core_mat.clone()),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));

    commands.spawn((
        LaserBeamGlow,
        Mesh3d(cyl_mesh.clone()),
        MeshMaterial3d(glow_mat),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));

    for i in 0..3 {
        commands.spawn((
            LaserPulseBead {
                phase: (i as f32) / 3.0,
            },
            Mesh3d(cyl_mesh.clone()),
            MeshMaterial3d(bead_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }

    let dot_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(
            lc.core_color_rgba.0,
            lc.core_color_rgba.1,
            lc.core_color_rgba.2,
            1.0,
        ),
        emissive: LinearRgba::new(
            lc.glow_color_rgba.0 * lc.emissive_strength,
            lc.glow_color_rgba.1 * lc.emissive_strength,
            lc.glow_color_rgba.2 * lc.emissive_strength,
            1.0,
        ),
        unlit: true,
        ..default()
    });
    commands.spawn((
        LaserImpactDot,
        Mesh3d(meshes.add(Sphere::new(lc.impact_dot_radius))),
        MeshMaterial3d(dot_mat.clone()),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));

    commands.spawn((
        LaserImpactRing,
        Mesh3d(meshes.add(Torus::new(
            lc.impact_ring_inner_radius,
            lc.impact_ring_outer_radius,
        ))),
        MeshMaterial3d(dot_mat),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
    ));

    // نشانه گر دایره ای زیبا و تاکتیکی موس
    let rc = &config.cursor_reticle;
    let norm_col = Color::srgba(
        rc.normal_color_rgba.0,
        rc.normal_color_rgba.1,
        rc.normal_color_rgba.2,
        rc.normal_color_rgba.3,
    );
    let max_expand_px = rc
        .fire_expand_px
        .max(rc.pickup_expand_px + rc.pickup_pulse_amplitude_px);
    let container_size = rc.outer_diameter_px + max_expand_px + rc.tick_length_px * 2.0 + 16.0;

    commands
        .spawn((
            ReticleRoot {
                current_spread_px: 0.0,
            },
            Pickable::IGNORE,
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: px(container_size),
                height: px(container_size),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|root| {
            root.spawn((
                ReticleOuterRing,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(rc.outer_diameter_px),
                    height: px(rc.outer_diameter_px),
                    border: UiRect::all(px(rc.outer_border_px)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(norm_col),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.10)),
            ));

            root.spawn((
                ReticleInnerRing,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(rc.inner_diameter_px),
                    height: px(rc.inner_diameter_px),
                    border: UiRect::all(px(rc.inner_border_px)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(norm_col),
                BackgroundColor(Color::NONE),
            ));

            root.spawn((
                ReticleCenterDot,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(rc.center_dot_px),
                    height: px(rc.center_dot_px),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(norm_col),
            ));

            for (dir, w, h) in [
                (ReticleTickDir::Top, rc.tick_thickness_px, rc.tick_length_px),
                (ReticleTickDir::Bottom, rc.tick_thickness_px, rc.tick_length_px),
                (ReticleTickDir::Left, rc.tick_length_px, rc.tick_thickness_px),
                (ReticleTickDir::Right, rc.tick_length_px, rc.tick_thickness_px),
            ] {
                root.spawn((
                    dir,
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(w),
                        height: px(h),
                        border_radius: BorderRadius::all(px(1.0)),
                        ..default()
                    },
                    BackgroundColor(norm_col),
                ));
            }

            let pickup_col = Color::srgba(
                rc.pickup_color_rgba.0,
                rc.pickup_color_rgba.1,
                rc.pickup_color_rgba.2,
                rc.pickup_color_rgba.3,
            );
            root.spawn((
                ReticlePickupHint,
                Pickable::IGNORE,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(container_size * 0.5 + rc.outer_diameter_px * 0.5 + rc.pickup_hint_offset_y_px),
                    ..default()
                },
                Text::new(rc.pickup_hint_text.clone()),
                TextFont {
                    font_size: FontSize::Px(rc.pickup_hint_font_size),
                    ..default()
                },
                TextColor(pickup_col),
            ));
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn laser_sight_gizmo_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    spectator: Res<ClientSpectatorState>,
    grenade_preview: Res<GrenadePreviewState>,
    muzzle_query: Query<&GlobalTransform, With<MuzzlePoint>>,
    render_state: Res<ClientRenderState>,
    mut core_query: Query<
        (&mut Transform, &mut Visibility),
        (
            With<LaserBeamCore>,
            Without<LaserBeamGlow>,
            Without<LaserPulseBead>,
            Without<LaserImpactDot>,
            Without<LaserImpactRing>,
        ),
    >,
    mut glow_query: Query<
        (&mut Transform, &mut Visibility),
        (
            With<LaserBeamGlow>,
            Without<LaserBeamCore>,
            Without<LaserPulseBead>,
            Without<LaserImpactDot>,
            Without<LaserImpactRing>,
        ),
    >,
    mut bead_query: Query<
        (&LaserPulseBead, &mut Transform, &mut Visibility),
        (
            Without<LaserBeamCore>,
            Without<LaserBeamGlow>,
            Without<LaserImpactDot>,
            Without<LaserImpactRing>,
        ),
    >,
    mut dot_query: Query<
        (&mut Transform, &mut Visibility),
        (
            With<LaserImpactDot>,
            Without<LaserBeamCore>,
            Without<LaserBeamGlow>,
            Without<LaserPulseBead>,
            Without<LaserImpactRing>,
        ),
    >,
    mut ring_query: Query<
        (&mut Transform, &mut Visibility),
        (
            With<LaserImpactRing>,
            Without<LaserBeamCore>,
            Without<LaserBeamGlow>,
            Without<LaserPulseBead>,
            Without<LaserImpactDot>,
        ),
    >,
) {
    let hide_laser = !match_flow.is_in_game()
        || spectator.is_spectator
        || grenade_preview.active
        || render_state.is_dead
        || render_state.traversal_active
        || render_state.current_locomotion == "swimming";

    if hide_laser {
        for (_, mut vis) in &mut core_query {
            *vis = Visibility::Hidden;
        }
        for (_, mut vis) in &mut glow_query {
            *vis = Visibility::Hidden;
        }
        for (_, _, mut vis) in &mut bead_query {
            *vis = Visibility::Hidden;
        }
        for (_, mut vis) in &mut dot_query {
            *vis = Visibility::Hidden;
        }
        for (_, mut vis) in &mut ring_query {
            *vis = Visibility::Hidden;
        }
        return;
    }

    let muzzle_pos = if let Ok(muzzle_gtf) = muzzle_query.single() {
        muzzle_gtf.translation()
    } else {
        render_state.soldier_pos
            + Vec3::new(0.0, config.combat.fallback_muzzle_offset_y, 0.0)
            + render_state.aim_world_dir * config.combat.fallback_muzzle_forward
    };

    let laser_end = render_state.laser_hit_pos;
    let delta = laser_end - muzzle_pos;
    let beam_len = delta.length();
    if beam_len <= 0.05 {
        return;
    }
    let beam_dir = delta / beam_len;
    let beam_rot = Quat::from_rotation_arc(Vec3::Y, beam_dir);
    let mid_pos = (muzzle_pos + laser_end) * 0.5;
    let t = time.elapsed_secs();

    let base_r = config.laser.beam_radius;
    let shimmer = 0.85 + 0.15 * (t * config.laser.pulse_speed).sin();
    let core_r = base_r * config.laser.beam_core_ratio * shimmer;
    let glow_r = base_r * (0.90 + 0.18 * (t * config.laser.pulse_speed * 0.7).cos());

    if let Ok((mut core_tf, mut core_vis)) = core_query.single_mut() {
        core_tf.translation = mid_pos;
        core_tf.rotation = beam_rot;
        core_tf.scale = Vec3::new(core_r, beam_len, core_r);
        *core_vis = Visibility::Visible;
    }

    if let Ok((mut glow_tf, mut glow_vis)) = glow_query.single_mut() {
        glow_tf.translation = mid_pos;
        glow_tf.rotation = beam_rot;
        glow_tf.scale = Vec3::new(glow_r, beam_len, glow_r);
        *glow_vis = Visibility::Visible;
    }

    let bead_len = (beam_len * 0.08).clamp(0.25, 0.85);
    let bead_r = base_r * 0.52;
    let speed_norm = config.laser.pulse_speed / beam_len.max(1.0);
    for (bead, mut b_tf, mut b_vis) in &mut bead_query {
        let u = (t * speed_norm + bead.phase).fract();
        b_tf.translation = muzzle_pos.lerp(laser_end, u);
        b_tf.rotation = beam_rot;
        b_tf.scale = Vec3::new(bead_r, bead_len, bead_r);
        *b_vis = Visibility::Visible;
    }

    let pulse = 0.85 + 0.25 * (t * config.laser.impact_pulse_speed).sin();
    if let Ok((mut dot_tf, mut dot_vis)) = dot_query.single_mut() {
        dot_tf.translation = laser_end;
        dot_tf.scale = Vec3::splat(pulse);
        *dot_vis = Visibility::Visible;
    }

    if let Ok((mut ring_tf, mut ring_vis)) = ring_query.single_mut() {
        ring_tf.translation = laser_end;
        ring_tf.rotation = Quat::from_rotation_y(t * 2.5);
        ring_tf.scale = Vec3::splat(0.85 + 0.30 * (t * config.laser.impact_pulse_speed).cos());
        *ring_vis = Visibility::Visible;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_cursor_sensitivity_system(
    match_flow: Res<ClientMatchFlow>,
    cam_settings: Res<UserCameraCursorSettings>,
    mut camera_control: ResMut<CameraControlState>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Ok(mut window) = window_query.single_mut() else {
        mouse_motion.clear();
        return;
    };
    let sens = cam_settings.cursor_sensitivity;
    if !match_flow.is_in_game() || !window.focused || (sens - 1.0).abs() < 0.01 {
        mouse_motion.clear();
        camera_control.virtual_cursor_pos = window.cursor_position();
        return;
    }

    let mut raw_delta = Vec2::ZERO;
    for ev in mouse_motion.read() {
        raw_delta += ev.delta;
    }

    if raw_delta.length_squared() <= 1e-6 {
        if let Some(pos) = window.cursor_position() {
            camera_control.virtual_cursor_pos = Some(pos);
        }
        return;
    }

    let win_w = window.width().max(1.0);
    let win_h = window.height().max(1.0);
    let scale = window.scale_factor().max(0.5);
    let base = camera_control
        .virtual_cursor_pos
        .or_else(|| window.cursor_position())
        .unwrap_or(Vec2::new(win_w * 0.5, win_h * 0.5));
    let next = Vec2::new(
        (base.x + (raw_delta.x / scale) * sens).clamp(0.0, (win_w - 1.0).max(0.0)),
        (base.y + (raw_delta.y / scale) * sens).clamp(0.0, (win_h - 1.0).max(0.0)),
    );
    window.set_cursor_position(Some(next));
    camera_control.virtual_cursor_pos = Some(next);
}

#[derive(SystemParam)]
struct CursorReticleRes<'w> {
    time: Res<'w, Time>,
    config: Res<'w, GameConfig>,
    items_cfg: Res<'w, ItemsConfig>,
    match_flow: Res<'w, ClientMatchFlow>,
    render_state: Res<'w, ClientRenderState>,
    shake: Res<'w, CameraShake>,
    shop_ui: Res<'w, ShopUiState>,
    settings_ui: Res<'w, SettingsUiState>,
    demo_session: Res<'w, demo_client::ActiveDemoSession>,
    spectator: Res<'w, ClientSpectatorState>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn cursor_reticle_system(
    r: CursorReticleRes,
    cam_q: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut window_query: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    mut root_query: Query<(&mut ReticleRoot, &mut Node, &mut Visibility), Without<ReticlePickupHint>>,
    mut outer_query: Query<
        (&mut Node, &mut BorderColor),
        (
            With<ReticleOuterRing>,
            Without<ReticleRoot>,
            Without<ReticleInnerRing>,
            Without<ReticleCenterDot>,
            Without<ReticleTickDir>,
            Without<ReticlePickupHint>,
        ),
    >,
    mut inner_query: Query<
        &mut BorderColor,
        (
            With<ReticleInnerRing>,
            Without<ReticleOuterRing>,
            Without<ReticleCenterDot>,
            Without<ReticleTickDir>,
            Without<ReticlePickupHint>,
        ),
    >,
    mut dot_query: Query<
        &mut BackgroundColor,
        (
            With<ReticleCenterDot>,
            Without<ReticleOuterRing>,
            Without<ReticleInnerRing>,
            Without<ReticleTickDir>,
            Without<ReticlePickupHint>,
        ),
    >,
    mut tick_query: Query<
        (&ReticleTickDir, &mut Node, &mut BackgroundColor),
        (
            Without<ReticleRoot>,
            Without<ReticleOuterRing>,
            Without<ReticleInnerRing>,
            Without<ReticleCenterDot>,
            Without<ReticlePickupHint>,
        ),
    >,
    mut pickup_hint_query: Query<
        (&mut Node, &mut Visibility),
        (
            With<ReticlePickupHint>,
            Without<ReticleRoot>,
            Without<ReticleOuterRing>,
            Without<ReticleInnerRing>,
            Without<ReticleCenterDot>,
            Without<ReticleTickDir>,
        ),
    >,
) {
    let Ok((window, mut cursor_options)) = window_query.single_mut() else {
        return;
    };
    let in_game = r.match_flow.is_in_game();

    let ui_cursor_needed = !in_game
        || r.shop_ui.is_open
        || r.settings_ui.is_open
        || r.shop_ui.pending_sell_slot.is_some()
        || r.shop_ui.is_pointer_over_hud_ui
        || r.shop_ui.is_dragging_item
        || r.demo_session.is_pointer_over_panel
        || r.spectator.is_spectator;

    if r.config.cursor_reticle.hide_os_cursor_in_game {
        if cursor_options.visible != ui_cursor_needed {
            cursor_options.visible = ui_cursor_needed;
        }
    }

    let Ok((mut reticle, mut root_node, mut root_vis)) = root_query.single_mut() else {
        return;
    };

    if ui_cursor_needed {
        if *root_vis != Visibility::Hidden {
            *root_vis = Visibility::Hidden;
        }
        return;
    }

    let Some(cursor_pos) = window.cursor_position() else {
        if *root_vis != Visibility::Hidden {
            *root_vis = Visibility::Hidden;
        }
        return;
    };

    if *root_vis != Visibility::Visible {
        *root_vis = Visibility::Visible;
    }
    let rc = &r.config.cursor_reticle;
    let max_expand_px = rc
        .fire_expand_px
        .max(rc.pickup_expand_px + rc.pickup_pulse_amplitude_px);
    let container_size = rc.outer_diameter_px + max_expand_px + rc.tick_length_px * 2.0 + 16.0;
    root_node.left = px(cursor_pos.x - container_size * 0.5);
    root_node.top = px(cursor_pos.y - container_size * 0.5);

    // تشخیص هاور موس روی آیتم پر سیمرغ روی زمین (برای تغییر حالت و رنگ نشانه‌گر)
    let hovering_simorgh_feather = if let Some(ref drop) = r.render_state.simorgh_feather_drop {
        if drop.is_visible && !r.render_state.is_dead {
            if let Ok((camera, cam_gt)) = cam_q.single() {
                if let Ok(ray) = camera.viewport_to_world(cam_gt, cursor_pos) {
                    let sf = &r.items_cfg.simorgh_feather;
                    let drop_center = drop.pos + Vec3::Y * sf.drop_hover_height;
                    ray_point_distance(ray.origin, *ray.direction, drop_center).0
                        <= sf.drop_click_radius
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };

    let dt = r.time.delta_secs();
    let target_spread = if hovering_simorgh_feather {
        let pulse = (r.time.elapsed_secs() * rc.pickup_pulse_speed).sin()
            * rc.pickup_pulse_amplitude_px;
        (rc.pickup_expand_px + pulse).max(0.0)
    } else if r.render_state.upper_action == UpperBodyAction::FiringRifle {
        rc.fire_expand_px
    } else {
        (r.shake.trauma * rc.fire_expand_px * 1.4).clamp(0.0, rc.fire_expand_px)
    };
    reticle.current_spread_px = reticle
        .current_spread_px
        + (target_spread - reticle.current_spread_px) * (rc.expand_recover_speed * dt).clamp(0.0, 1.0);

    let active_rgba = if hovering_simorgh_feather {
        rc.pickup_color_rgba
    } else if r.render_state.upper_action == UpperBodyAction::Reloading {
        rc.reload_color_rgba
    } else if r.render_state.aim_locked_on_enemy {
        rc.locked_color_rgba
    } else {
        rc.normal_color_rgba
    };
    let active_col = Color::srgba(active_rgba.0, active_rgba.1, active_rgba.2, active_rgba.3);

    let outer_d = rc.outer_diameter_px + reticle.current_spread_px;
    if let Ok((mut outer_node, mut outer_border)) = outer_query.single_mut() {
        outer_node.width = px(outer_d);
        outer_node.height = px(outer_d);
        *outer_border = BorderColor::all(active_col);
    }

    if let Ok(mut inner_border) = inner_query.single_mut() {
        *inner_border = BorderColor::all(active_col);
    }

    if let Ok(mut dot_bg) = dot_query.single_mut() {
        *dot_bg = BackgroundColor(active_col);
    }

    let center = container_size * 0.5;
    let outer_r = outer_d * 0.5;
    for (dir, mut tick_node, mut tick_bg) in &mut tick_query {
        *tick_bg = BackgroundColor(active_col);
        match dir {
            ReticleTickDir::Top => {
                tick_node.left = px(center - rc.tick_thickness_px * 0.5);
                tick_node.top = px(center - outer_r - rc.tick_length_px * 0.65);
            }
            ReticleTickDir::Bottom => {
                tick_node.left = px(center - rc.tick_thickness_px * 0.5);
                tick_node.top = px(center + outer_r - rc.tick_length_px * 0.35);
            }
            ReticleTickDir::Left => {
                tick_node.left = px(center - outer_r - rc.tick_length_px * 0.65);
                tick_node.top = px(center - rc.tick_thickness_px * 0.5);
            }
            ReticleTickDir::Right => {
                tick_node.left = px(center + outer_r - rc.tick_length_px * 0.35);
                tick_node.top = px(center - rc.tick_thickness_px * 0.5);
            }
        }
    }

    if let Ok((mut hint_node, mut hint_vis)) = pickup_hint_query.single_mut() {
        if hovering_simorgh_feather {
            hint_node.top = px(center + outer_r + rc.pickup_hint_offset_y_px);
            if *hint_vis != Visibility::Visible {
                *hint_vis = Visibility::Visible;
            }
        } else if *hint_vis != Visibility::Hidden {
            *hint_vis = Visibility::Hidden;
        }
    }
}

fn gameplay_fx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut flash_query: Query<(Entity, &mut MuzzleFlash)>,
    mut smoke_query: Query<(Entity, &mut Transform, &mut ExplosionSmokeParticle)>,
    mut led_query: Query<(&mut GrenadeBlinkLed, &GlobalTransform, &mut PointLight)>,
) {
    let t_secs = time.elapsed_secs();
    let dt = time.delta_secs();
    let blink_on = (t_secs * 16.0).sin() > 0.0;
    for (mut led, gtf, mut light) in &mut led_query {
        if blink_on && !led.was_on {
            audio_q.0.push(ClientAudioEvent::GrenadeBeep {
                pos: gtf.translation(),
            });
        }
        led.was_on = blink_on;
        light.intensity = if blink_on { 360_000.0 } else { 40_000.0 };
        if let Some(mut mat) = materials.get_mut(&led.mat) {
            let (cr, cg, cb) = led.color_rgb;
            mat.emissive = if blink_on {
                LinearRgba::new(cr * 28.0 + 4.0, cg * 28.0 + 4.0, cb * 28.0 + 4.0, 1.0)
            } else {
                LinearRgba::new(cr * 2.0, cg * 2.0, cb * 2.0, 1.0)
            };
        }
    }
    for (entity, mut tf, mut sp) in &mut smoke_query {
        sp.timer.tick(time.delta());
        tf.translation += sp.vel * dt;
        sp.vel *= (1.0 - 1.4 * dt).max(0.1);
        let frac = sp.timer.fraction();
        let s = sp.start_scale.lerp(sp.end_scale, frac) * (1.0 - (frac - 0.70).max(0.0) * 3.0).max(0.05);
        tf.scale = Vec3::splat(s);
        if sp.timer.is_finished() {
            safe_despawn(&mut commands, entity);
        }
    }
    for (entity, mut flash) in &mut flash_query {
        flash.timer.tick(time.delta());
        if flash.timer.is_finished() {
            safe_despawn(&mut commands, entity);
        }
    }


}

#[derive(SystemParam)]
struct CameraFollowExtraParams<'w, 's> {
    pause_state: Res<'w, LatestPauseState>,
    chat_state: Res<'w, ChatUiState>,
    shop_ui: Res<'w, ShopUiState>,
    settings_ui: Res<'w, SettingsUiState>,
    latest_couriers: Res<'w, LatestCouriers>,
    latest_remotes: Res<'w, LatestRemotePlayers>,
    cam_settings: Res<'w, UserCameraCursorSettings>,
    spectator: ResMut<'w, ClientSpectatorState>,
    mouse_wheel: MessageReader<'w, 's, MouseWheel>,
    courier_ctrl: ResMut<'w, CourierControlState>,
    inspected: ResMut<'w, InspectedUnit>,
    camera_control: ResMut<'w, CameraControlState>,
}

#[allow(clippy::too_many_arguments)]
fn camera_follow_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    mut shake: ResMut<CameraShake>,
    mut render_state: ResMut<ClientRenderState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    mut ex: CameraFollowExtraParams,
    window_query: Query<&Window, With<PrimaryWindow>>,
    soldier_query: Query<&Transform, (With<SoldierMarker>, Without<MobaCamera>)>,
    mut camera_query: Query<&mut Transform, With<MobaCamera>>,
    mut last_mid_cursor: Local<Option<Vec2>>,
    mut last_f2_time: Local<Option<f32>>,
    mut smoothed_focus: Local<Option<Vec3>>,
) {
    if !match_flow.is_in_game() {
        *smoothed_focus = None;
        return;
    }
    let Ok(soldier_tf) = soldier_query.single() else { return };
    let Ok(mut camera_tf) = camera_query.single_mut() else { return };

    let dt = time.delta_secs();
    let now_secs = time.elapsed_secs();
    let half_x = config.map.map_dimensions.0 * 0.5;
    let half_z = config.map.map_dimensions.1 * 0.5;

    if ex.spectator.is_spectator {
        let mut wheel_delta = 0.0_f32;
        for ev in ex.mouse_wheel.read() {
            wheel_delta += ev.y;
        }
        if wheel_delta.abs() > 1e-4 {
            ex.spectator.zoom_distance = (ex.spectator.zoom_distance - wheel_delta * 2.5).clamp(
                config.spectator.free_camera_min_zoom,
                config.spectator.free_camera_max_zoom,
            );
        }

        let mut manual_pan = false;
        let mut kb_dir = Vec2::ZERO;
        if keyboard.pressed(KeyCode::KeyW) || keyboard.pressed(KeyCode::ArrowUp) {
            kb_dir.y -= 1.0;
        }
        if keyboard.pressed(KeyCode::KeyS) || keyboard.pressed(KeyCode::ArrowDown) {
            kb_dir.y += 1.0;
        }
        if keyboard.pressed(KeyCode::KeyA) || keyboard.pressed(KeyCode::ArrowLeft) {
            kb_dir.x -= 1.0;
        }
        if keyboard.pressed(KeyCode::KeyD) || keyboard.pressed(KeyCode::ArrowRight) {
            kb_dir.x += 1.0;
        }
        if kb_dir != Vec2::ZERO {
            let dir_n = kb_dir.normalize();
            let base = ex.camera_control.free_look_target.unwrap_or(Vec3::ZERO);
            let pan_speed = config.spectator.free_camera_pan_speed;
            let next_x = (base.x + dir_n.x * pan_speed * dt).clamp(-half_x, half_x);
            let next_z = (base.z + dir_n.y * pan_speed * dt).clamp(-half_z, half_z);
            ex.camera_control.free_look_target = Some(Vec3::new(next_x, base.y, next_z));
            manual_pan = true;
        }

        if mouse_button.pressed(MouseButton::Middle) {
            if let Ok(window) = window_query.single() {
                if let Some(cursor) = window.cursor_position() {
                    if let Some(prev) = *last_mid_cursor {
                        let delta = cursor - prev;
                        if delta.length_squared() > 0.01 {
                            let base = ex.camera_control.free_look_target.unwrap_or(Vec3::ZERO);
                            let base_cam_dist = Vec3::new(
                                config.camera.offset.0,
                                config.camera.offset.1,
                                config.camera.offset.2,
                            )
                            .length()
                            .max(0.01);
                            let pan_speed = 0.065 * (ex.spectator.zoom_distance / base_cam_dist);
                            let next_x = (base.x - delta.x * pan_speed).clamp(-half_x, half_x);
                            let next_z = (base.z - delta.y * pan_speed).clamp(-half_z, half_z);
                            ex.camera_control.free_look_target = Some(Vec3::new(next_x, base.y, next_z));
                            manual_pan = true;
                        }
                    }
                    *last_mid_cursor = Some(cursor);
                }
            }
        } else {
            *last_mid_cursor = None;
        }

        if !ex.spectator.is_scrubbing_timeline
            && !ex.camera_control.is_dragging_minimap
            && !mouse_button.pressed(MouseButton::Middle)
        {
            if let Ok(window) = window_query.single() {
                if let Some(cursor) = window.cursor_position() {
                    let win_w = window.width().max(1.0);
                    let win_h = window.height().max(1.0);
                    let margin = config.spectator.free_camera_edge_scroll_margin_px;
                    let mut edge_dir = Vec2::ZERO;
                    if cursor.x <= margin {
                        edge_dir.x -= 1.0;
                    } else if cursor.x >= win_w - margin {
                        edge_dir.x += 1.0;
                    }
                    if cursor.y <= margin {
                        edge_dir.y -= 1.0;
                    } else if cursor.y >= win_h - margin {
                        edge_dir.y += 1.0;
                    }
                    if edge_dir != Vec2::ZERO {
                        let dir_n = edge_dir.normalize();
                        let base = ex.camera_control.free_look_target.unwrap_or(Vec3::ZERO);
                        let pan_speed = config.spectator.free_camera_pan_speed;
                        let next_x = (base.x + dir_n.x * pan_speed * dt).clamp(-half_x, half_x);
                        let next_z = (base.z + dir_n.y * pan_speed * dt).clamp(-half_z, half_z);
                        ex.camera_control.free_look_target = Some(Vec3::new(next_x, base.y, next_z));
                        manual_pan = true;
                    }
                }
            }
        }

        if manual_pan || ex.camera_control.is_dragging_minimap {
            ex.spectator.camera_mode = SpectatorCameraMode::FreeCamera;
        }

        match ex.spectator.camera_mode {
            SpectatorCameraMode::FreeCamera => {
                if ex.camera_control.free_look_target.is_none() {
                    ex.camera_control.free_look_target = Some(Vec3::ZERO);
                }
            }
            SpectatorCameraMode::HeroChase => {
                let target_hero = ex
                    .spectator
                    .chase_slot_index
                    .and_then(|slot| ex.latest_remotes.0.iter().find(|r| r.slot_index == slot))
                    .or_else(|| ex.latest_remotes.0.iter().find(|r| !r.is_dead))
                    .or_else(|| ex.latest_remotes.0.first());
                if let Some(rp) = target_hero {
                    ex.spectator.chase_slot_index = Some(rp.slot_index);
                    ex.camera_control.free_look_target = Some(rp.pos);
                }
            }
            SpectatorCameraMode::Directed => {
                ex.spectator.directed_switch_cooldown =
                    (ex.spectator.directed_switch_cooldown - dt).max(0.0);
                if ex.spectator.directed_switch_cooldown <= 0.0 || ex.spectator.directed_focus_slot.is_none() {
                    let mut best_slot: Option<usize> = None;
                    let mut best_score = f32::NEG_INFINITY;
                    for rp in &ex.latest_remotes.0 {
                        if rp.is_dead {
                            continue;
                        }
                        let mut nearest_enemy_dist = 999.0_f32;
                        for other in &ex.latest_remotes.0 {
                            if other.team != rp.team && !other.is_dead {
                                let d = rp.pos.distance(other.pos);
                                if d < nearest_enemy_dist {
                                    nearest_enemy_dist = d;
                                }
                            }
                        }
                        let hp_ratio = if rp.max_hp > 1.0 { rp.hp / rp.max_hp } else { 1.0 };
                        let combat_score = (120.0 - nearest_enemy_dist.min(120.0)) + (1.0 - hp_ratio) * 35.0;
                        if combat_score > best_score {
                            best_score = combat_score;
                            best_slot = Some(rp.slot_index);
                        }
                    }
                    if best_slot.is_some() {
                        ex.spectator.directed_focus_slot = best_slot;
                        ex.spectator.directed_switch_cooldown = 4.0;
                    }
                }
                if let Some(slot) = ex.spectator.directed_focus_slot {
                    if let Some(rp) = ex.latest_remotes.0.iter().find(|r| r.slot_index == slot) {
                        ex.camera_control.free_look_target = Some(rp.pos);
                    }
                }
            }
        }

        let target_xz = ex.camera_control.free_look_target.unwrap_or(Vec3::ZERO);
        let terrain_y = moba_shared::sample_camera_focus_y(&config, target_xz.x, target_xz.z);
        let desired_focus = Vec3::new(target_xz.x, terrain_y, target_xz.z);
        let cam_alpha = (1.0 - (-config.camera.follow_lerp_speed * dt).exp()).clamp(0.0, 1.0);
        let cur_focus = match *smoothed_focus {
            Some(prev) => prev.lerp(desired_focus, cam_alpha),
            None => desired_focus,
        };
        *smoothed_focus = Some(cur_focus);
        let base_offset = Vec3::new(
            config.camera.offset.0,
            config.camera.offset.1,
            config.camera.offset.2,
        );
        let camera_offset = base_offset.normalize_or_zero() * ex.spectator.zoom_distance;
        camera_tf.translation = cur_focus + camera_offset;
        camera_tf.look_at(cur_focus, Vec3::Y);
        return;
    } else {
        ex.mouse_wheel.clear();
    }

    // دوبار زدن پشت‌سرهم F2: فعال‌سازی کنترل Courier و انتقال دوربین روی Courier
    if !ex.chat_state.is_open
        && !ex.shop_ui.is_open
        && !ex.settings_ui.is_open
        && keyboard.just_pressed(KeyCode::F2)
    {
        let is_double_tap = last_f2_time.is_some_and(|prev| (now_secs - prev) <= 0.38);
        *last_f2_time = Some(now_secs);
        if is_double_tap {
            if let Some(my_c) = ex.latest_couriers
                .0
                .iter()
                .find(|c| Some(c.owner_slot) == match_flow.your_slot)
            {
                ex.courier_ctrl.selected = true;
                *ex.inspected = InspectedUnit::OwnCourier;
                ex.camera_control.free_look_target = Some(Vec3::new(my_c.pos.x, 0.0, my_c.pos.z));
            }
        }
    }

    if !ex.chat_state.is_open && !ex.shop_ui.is_open && !ex.settings_ui.is_open && keyboard.just_pressed(KeyCode::KeyC) {
        ex.camera_control.camera_unlocked = !ex.camera_control.camera_unlocked;
        if ex.camera_control.camera_unlocked {
            if ex.camera_control.free_look_target.is_none() {
                ex.camera_control.free_look_target = Some(soldier_tf.translation);
            }
        } else {
            ex.camera_control.free_look_target = None;
        }
    }

    // جابجایی دوربین با نگه داشتن غلطک موس (Middle Mouse)
    if !ex.chat_state.is_open && !ex.shop_ui.is_open && !ex.settings_ui.is_open && mouse_button.pressed(MouseButton::Middle) {
        if let Ok(window) = window_query.single() {
            if let Some(cursor) = window.cursor_position() {
                if let Some(prev) = *last_mid_cursor {
                    let delta = cursor - prev;
                    if delta.length_squared() > 0.01 {
                        let base = ex.camera_control
                            .free_look_target
                            .unwrap_or(soldier_tf.translation);
                        let pan_speed = 0.065;
                        let next_x = (base.x - delta.x * pan_speed).clamp(-half_x, half_x);
                        let next_z = (base.z - delta.y * pan_speed).clamp(-half_z, half_z);
                        ex.camera_control.free_look_target = Some(Vec3::new(next_x, base.y, next_z));
                    }
                }
                *last_mid_cursor = Some(cursor);
            }
        }
    } else {
        *last_mid_cursor = None;
    }

    // جابجایی دوربین با بردن نشانه‌گر موس به لبه‌های صفحه هنگام آزاد بودن دوربین (قابل تنظیم در Settings)
    if ex.camera_control.camera_unlocked
        && ex.cam_settings.edge_pan_enabled
        && !ex.chat_state.is_open
        && !ex.shop_ui.is_open
        && !ex.settings_ui.is_open
        && !ex.camera_control.is_dragging_minimap
        && !mouse_button.pressed(MouseButton::Middle)
    {
        if let Ok(window) = window_query.single() {
            if let Some(cursor) = window.cursor_position() {
                let win_w = window.width().max(1.0);
                let win_h = window.height().max(1.0);
                let margin = ex.cam_settings.edge_pan_margin_px;
                let mut edge_dir = Vec2::ZERO;
                if cursor.x <= margin {
                    edge_dir.x -= 1.0;
                } else if cursor.x >= win_w - margin {
                    edge_dir.x += 1.0;
                }
                if cursor.y <= margin {
                    edge_dir.y -= 1.0;
                } else if cursor.y >= win_h - margin {
                    edge_dir.y += 1.0;
                }
                if edge_dir != Vec2::ZERO {
                    let dir_n = edge_dir.normalize();
                    let base = ex.camera_control
                        .free_look_target
                        .unwrap_or(soldier_tf.translation);
                    let pan_speed = ex.cam_settings.edge_pan_speed;
                    let next_x = (base.x + dir_n.x * pan_speed * dt)
                        .clamp(-half_x, half_x);
                    let next_z = (base.z + dir_n.y * pan_speed * dt)
                        .clamp(-half_z, half_z);
                    ex.camera_control.free_look_target = Some(Vec3::new(next_x, base.y, next_z));
                }
            }
        }
    }

    shake.trauma = (shake.trauma - config.camera.trauma_decay_rate * dt).max(0.0);
    let shake_power = shake.trauma * shake.trauma;

    let mut roar_rumble = Vec3::ZERO;
    if shake.roar_remaining_secs > 0.0 {
        shake.roar_remaining_secs = (shake.roar_remaining_secs - dt).max(0.0);
        let frac = (shake.roar_remaining_secs / shake.roar_total_secs.max(0.05)).clamp(0.0, 1.0);
        let env = frac * frac;
        let t_q = time.elapsed_secs();
        let qx = (t_q * 47.0).sin() * 0.65 + (render_state.next_fx_rand() - 0.5) * 0.7;
        let qy = (t_q * 59.0).cos() * 0.45 + (render_state.next_fx_rand() - 0.5) * 0.5;
        let qz = (t_q * 53.0).sin() * 0.65 + (render_state.next_fx_rand() - 0.5) * 0.7;
        roar_rumble = Vec3::new(qx, qy, qz) * (shake.roar_intensity * env);
    }

    let rx = render_state.next_fx_rand();
    let ry = render_state.next_fx_rand();
    let rz = render_state.next_fx_rand();
    let amp = config.camera.shake_amplitude;
    let shake_offset = Vec3::new(
        (rx - 0.5) * amp.0 * shake_power,
        (ry - 0.5) * amp.1 * shake_power,
        (rz - 0.5) * amp.2 * shake_power,
    ) + roar_rumble;

    let mut desired_lead = Vec3::ZERO;
    if ex.camera_control.free_look_target.is_none()
        && !ex.camera_control.is_pointer_over_minimap
        && !ex.camera_control.is_dragging_minimap
        && !ex.chat_state.is_open
        && ex.pause_state.0.phase == PausePhase::Running
    {
        if let Ok(window) = window_query.single() {
            if let Some(cursor) = window.cursor_position() {
                let win_w = window.width().max(1.0);
                let win_h = window.height().max(1.0);
                let nx = ((cursor.x / win_w) - 0.5) * 2.0;
                let ny = ((cursor.y / win_h) - 0.5) * 2.0;
                let vec2 = Vec2::new(nx, ny);
                let mag = vec2.length().min(1.0);
                let dz = if ny > 0.0 {
                    config.camera.cursor_lead_deadzone_ratio * 0.65
                } else {
                    config.camera.cursor_lead_deadzone_ratio
                };
                let reach_scale = ex.cam_settings.cursor_lead_scale;
                if mag > dz && mag > 1e-4 && reach_scale > 0.001 {
                    let t = ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0);
                    let smooth = t * t * (3.0 - 2.0 * t);
                    let dir = vec2 / mag;
                    let max_z = if dir.y > 0.0 {
                        config.camera.cursor_lead_max_distance_down_z
                    } else {
                        config.camera.cursor_lead_max_distance_z
                    };
                    desired_lead = Vec3::new(
                        dir.x * smooth * config.camera.cursor_lead_max_distance_x * reach_scale,
                        0.0,
                        dir.y * smooth * max_z * reach_scale,
                    );
                }
            }
        }
    }

    let lead_alpha = (1.0 - (-config.camera.cursor_lead_lerp_speed * dt).exp()).clamp(0.0, 1.0);
    ex.camera_control.current_cursor_lead =
        ex.camera_control.current_cursor_lead.lerp(desired_lead, lead_alpha);

    let camera_offset = Vec3::new(
        config.camera.offset.0,
        config.camera.offset.1,
        config.camera.offset.2,
    );

    let desired_focus = if let Some(free_target) = ex.camera_control.free_look_target {
        // در حالت Free-Look ارتفاع دوربین بر اساس سطح همان نقطه (پل مرکزی، لاین‌ها، فلات یا سطح آب دره) تنظیم می‌شود
        let terrain_y = moba_shared::sample_camera_focus_y(&config, free_target.x, free_target.z);
        Vec3::new(free_target.x, terrain_y, free_target.z)
    } else {
        let mut focus = soldier_tf.translation + ex.camera_control.current_cursor_lead;
        focus.y = focus.y.max(0.0);
        focus
    };

    let cam_alpha = (1.0 - (-config.camera.follow_lerp_speed * dt).exp()).clamp(0.0, 1.0);
    let cur_focus = match *smoothed_focus {
        Some(prev) => prev.lerp(desired_focus, cam_alpha),
        None => desired_focus,
    };
    *smoothed_focus = Some(cur_focus);

    // هم translation و هم look_at از یک نقطه مشترک (cur_focus) استفاده می‌کنند تا دوربین هرگز نچرخد
    camera_tf.translation = cur_focus + camera_offset + shake_offset;
    camera_tf.look_at(
        cur_focus + shake_offset * config.camera.look_at_shake_factor,
        Vec3::Y,
    );
}

fn soldier_animation_player_system(
    config: Res<GameConfig>,
    hero_hud: Res<LatestHeroSnapshot>,
    mut render_state: ResMut<ClientRenderState>,
    anim_assets: Option<Res<SoldierAnimationAssets>>,
    mut lower_query: Query<
        (&mut AnimationPlayer, &mut AnimationTransitions),
        (With<LowerBodyAnimationPlayer>, Without<UpperBodyAnimationPlayer>),
    >,
    mut upper_query: Query<
        (&mut AnimationPlayer, &mut AnimationTransitions),
        (With<UpperBodyAnimationPlayer>, Without<LowerBodyAnimationPlayer>),
    >,
) {
    let Some(anim_assets) = anim_assets else { return };
    let Ok((mut lower_player, mut lower_trans)) = lower_query.single_mut() else { return };
    let Ok((mut upper_player, mut upper_trans)) = upper_query.single_mut() else { return };

    if render_state.is_dead {
        let die_key = render_state.death_anim_name.clone();
        if render_state.previous_lower_anim != die_key {
            let node = anim_assets.require_node(&die_key);
            let blend = Duration::from_millis(config.animations.death_blend_ms);
            lower_trans.play(&mut lower_player, node, blend).replay();
            upper_trans.play(&mut upper_player, node, blend).replay();
            render_state.previous_lower_anim = die_key.clone();
            render_state.previous_upper_anim = die_key;
        }
        return;
    }

    if render_state.traversal_active {
        let trav_key = render_state.traversal_anim_name.clone();
        if render_state.previous_lower_anim != trav_key {
            let node = anim_assets.require_node(&trav_key);
            let blend = Duration::from_millis(config.animations.traversal_blend_ms);
            let server_dur = render_state.traversal_duration.max(0.05);
            let clip_dur = anim_assets.clip_duration(&trav_key).unwrap_or(server_dur);
            let speed = if trav_key == "end_swing" {
                1.0
            } else {
                (clip_dur / server_dur).max(0.1)
            };
            let is_looping_trav = trav_key == "fall";

            let l_act = lower_trans.play(&mut lower_player, node, blend);
            l_act.resume();
            if is_looping_trav {
                l_act.repeat();
            } else {
                l_act.set_repeat(bevy::animation::RepeatAnimation::Never);
                l_act.set_speed(speed);
                l_act.replay();
            }

            let u_act = upper_trans.play(&mut upper_player, node, blend);
            u_act.resume();
            if is_looping_trav {
                u_act.repeat();
            } else {
                u_act.set_repeat(bevy::animation::RepeatAnimation::Never);
                u_act.set_speed(speed);
                u_act.replay();
            }

            render_state.previous_lower_anim = trav_key.clone();
            render_state.previous_upper_anim = trav_key;
        }
        return;
    }

    let loco_blend = Duration::from_millis(config.animations.locomotion_blend_ms);
    let is_wall_climb_loco = render_state.current_locomotion.starts_with("climbing_");
    if is_wall_climb_loco {
        let is_paused = render_state.current_locomotion.ends_with("_paused");
        let clip_name = render_state
            .current_locomotion
            .strip_suffix("_paused")
            .unwrap_or(&render_state.current_locomotion);
        let climb_node = anim_assets.get_or_fallback(clip_name, "freehang_climb");
        let climb_speed = if is_paused {
            0.0
        } else {
            config.hero_by_id(&hero_hud.0.hero_id).wall_climb.anim_speed_scale
        };

        let prev_base = render_state
            .previous_lower_anim
            .strip_suffix("_paused")
            .unwrap_or(&render_state.previous_lower_anim);
        if prev_base != clip_name || !lower_player.is_playing_animation(climb_node) {
            let l_act = lower_trans
                .play(&mut lower_player, climb_node, loco_blend)
                .repeat();
            l_act.set_speed(climb_speed);
            let u_act = upper_trans
                .play(&mut upper_player, climb_node, loco_blend)
                .repeat();
            u_act.set_speed(climb_speed);
        } else if render_state.previous_lower_anim != render_state.current_locomotion {
            if let Some(l_act) = lower_player.animation_mut(climb_node) {
                l_act.set_speed(climb_speed);
            }
            if let Some(u_act) = upper_player.animation_mut(climb_node) {
                u_act.set_speed(climb_speed);
            }
        }
        render_state.previous_lower_anim = render_state.current_locomotion.clone();
        render_state.previous_upper_anim = render_state.current_locomotion.clone();
        return;
    }

    let fallback_anim = if render_state.current_locomotion == "swimming" {
        "walk_forward"
    } else {
        "idle"
    };
    let lower_node = anim_assets.get_or_fallback(&render_state.current_locomotion, fallback_anim);

    let loco_anim_speed =
        config.compute_locomotion_anim_speed(&render_state.current_locomotion, hero_hud.0.move_speed);

    if render_state.current_locomotion != render_state.previous_lower_anim
        || !lower_player.is_playing_animation(lower_node)
    {
        let active = lower_trans
            .play(&mut lower_player, lower_node, loco_blend)
            .repeat();
        active.set_speed(loco_anim_speed);
        render_state.previous_lower_anim = render_state.current_locomotion.clone();
    } else if let Some(active) = lower_player.animation_mut(lower_node) {
        active.set_speed(loco_anim_speed);
    }

    match render_state.upper_action {
        UpperBodyAction::TossGrenade => {
            if render_state.previous_upper_anim != "toss_grenade" {
                let node = anim_assets.require_node("toss_grenade");
                let throw_dur = hero_hud.0.grenade_throw_duration_secs.max(0.05);
                let clip_dur = anim_assets.clip_duration("toss_grenade").unwrap_or(throw_dur);
                let speed = (clip_dur / throw_dur).max(0.1);
                let active = upper_trans.play(
                    &mut upper_player,
                    node,
                    Duration::from_millis(config.animations.grenade_blend_ms),
                );
                active.set_speed(speed);
                active.replay();
                render_state.previous_upper_anim = "toss_grenade".to_string();
            }
        }
        UpperBodyAction::Reloading => {
            if render_state.previous_upper_anim != "reloading" {
                let node = anim_assets.require_node("reloading");
                let base_dur = config.exact_anim_duration("reloading");
                let speed = (base_dur / hero_hud.0.reload_duration_secs.max(0.1)).max(0.5);
                let active = upper_trans.play(
                    &mut upper_player,
                    node,
                    Duration::from_millis(config.animations.reload_blend_ms),
                );
                active.set_speed(speed);
                active.replay();
                render_state.previous_upper_anim = "reloading".to_string();
            }
        }
        UpperBodyAction::FiringRifle => {
            if hero_hud.0.active_weapon == ActiveWeaponSlot::Pistol {
                let pistol_node = anim_assets.get_or_fallback("pistol_run", "rifle_aiming_idle");
                if render_state.previous_upper_anim != "pistol_run"
                    || !upper_player.is_playing_animation(pistol_node)
                {
                    upper_trans
                        .play(&mut upper_player, pistol_node, loco_blend)
                        .repeat();
                    render_state.previous_upper_anim = "pistol_run".to_string();
                }
            } else {
                let aim_node = anim_assets.get_or_fallback("rifle_aiming_idle", "idle");
                if render_state.previous_upper_anim != "rifle_aiming_idle"
                    || !upper_player.is_playing_animation(aim_node)
                {
                    upper_trans
                        .play(&mut upper_player, aim_node, loco_blend)
                        .repeat();
                    render_state.previous_upper_anim = "rifle_aiming_idle".to_string();
                }
            }
        }
        UpperBodyAction::None => {
            let in_deep_water_anim = render_state.current_locomotion == "swimming"
                || render_state.current_locomotion == "treading_water";
            let is_running_loco = render_state.current_locomotion.starts_with("run_");
            let hero_cfg = config
                .heroes
                .iter()
                .find(|h| h.id == hero_hud.0.hero_id)
                .unwrap_or_else(|| config.active_hero(0));
            let run_upper_cfg = hero_cfg.weapon_models.run_upper_anim.as_str();

            if hero_hud.0.active_weapon == ActiveWeaponSlot::Pistol && !in_deep_water_anim {
                let node = anim_assets.get_or_fallback("pistol_run", "rifle_aiming_idle");
                if render_state.previous_upper_anim != "pistol_run"
                    || !upper_player.is_playing_animation(node)
                {
                    upper_trans
                        .play(&mut upper_player, node, loco_blend)
                        .repeat();
                    render_state.previous_upper_anim = "pistol_run".to_string();
                }
            } else if !in_deep_water_anim && is_running_loco && run_upper_cfg != "same" {
                let node = anim_assets.get_or_fallback(run_upper_cfg, "rifle_aiming_idle");
                if render_state.previous_upper_anim != run_upper_cfg
                    || !upper_player.is_playing_animation(node)
                {
                    upper_trans
                        .play(&mut upper_player, node, loco_blend)
                        .repeat();
                    render_state.previous_upper_anim = run_upper_cfg.to_string();
                }
            } else if !in_deep_water_anim && !is_running_loco {
                let aim_node = anim_assets.get_or_fallback("rifle_aiming_idle", "idle");
                if render_state.previous_upper_anim != "rifle_aiming_idle"
                    || !upper_player.is_playing_animation(aim_node)
                {
                    upper_trans
                        .play(&mut upper_player, aim_node, loco_blend)
                        .repeat();
                    render_state.previous_upper_anim = "rifle_aiming_idle".to_string();
                }
            } else if render_state.previous_upper_anim != render_state.current_locomotion
                || !upper_player.is_playing_animation(lower_node)
            {
                let lower_seek_opt = lower_player.animation(lower_node).map(|a| a.seek_time());
                let active = upper_trans
                    .play(&mut upper_player, lower_node, loco_blend)
                    .repeat();
                active.set_speed(loco_anim_speed);
                if let Some(lower_seek) = lower_seek_opt {
                    active.seek_to(lower_seek);
                }
                render_state.previous_upper_anim = render_state.current_locomotion.clone();
            } else if let Some(active) = upper_player.animation_mut(lower_node) {
                active.set_speed(loco_anim_speed);
            }
        }
    }
}


fn update_map_object_labels_system(
    config: Res<GameConfig>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    target_transforms: Query<&GlobalTransform>,
    mut label_query: Query<(&MapObjectLabel, &mut Node, &mut Visibility)>,
) {
    if !config.map.show_object_labels {
        for (_, _, mut vis) in &mut label_query {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
        return;
    }

    let Ok(window) = window_query.single() else {
        return;
    };
    let Ok((camera, camera_gtf)) = camera_query.single() else {
        return;
    };

    let win_w = window.width();
    let win_h = window.height();

    for (label, mut node, mut vis) in &mut label_query {
        let Ok(target_gtf) = target_transforms.get(label.target_entity) else {
            *vis = Visibility::Hidden;
            continue;
        };

        let world_pos = target_gtf.translation() + label.world_offset;
        if let Ok(viewport_pos) = camera.world_to_viewport(camera_gtf, world_pos) {
            if viewport_pos.x >= -80.0
                && viewport_pos.x <= win_w + 80.0
                && viewport_pos.y >= -40.0
                && viewport_pos.y <= win_h + 40.0
            {
                node.left = px(viewport_pos.x);
                node.top = px(viewport_pos.y);
                *vis = Visibility::Visible;
            } else {
                *vis = Visibility::Hidden;
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
}


// -----------------------------------------------------------------------------
// سیستم مینی‌مپ دقیق (پایین سمت راست) + کلیک و درگ برای انتقال دوربین
// -----------------------------------------------------------------------------

fn world_to_minimap_uv(config: &GameConfig, world_x: f32, world_z: f32) -> Vec2 {
    let map_w = config.map.map_dimensions.0.max(1.0);
    let map_h = config.map.map_dimensions.1.max(1.0);
    Vec2::new(
        (world_x / map_w + 0.5).clamp(0.0, 1.0),
        (world_z / map_h + 0.5).clamp(0.0, 1.0),
    )
}

fn spawn_minimap_ui(commands: &mut Commands, config: &GameConfig, minimap_handle: Handle<Image>, fog_handle: Handle<Image>) {
    let mut target_dots = Vec::new();
    for index in 0..config.targets.len() {
        target_dots.push(index);
    }

    commands
        .spawn((
            MinimapRoot,
            Node {
                position_type: PositionType::Absolute,
                right: px(MINIMAP_MARGIN_PX),
                bottom: px(MINIMAP_MARGIN_PX),
                width: px(MINIMAP_WIDTH_PX),
                height: px(MINIMAP_HEIGHT_PX),
                border: UiRect::all(px(2.0)),
                border_radius: BorderRadius::all(px(6.0)),
                overflow: Overflow::clip(),
                ..default()
            },
            BorderColor::all(Color::srgba(0.65, 0.72, 0.80, 0.85)),
            BackgroundColor(Color::srgba(0.06, 0.08, 0.11, 0.94)),
        ))
        .with_children(|parent| {
            // تصویر پس‌زمینه رندر شده از تمام مسیرها، رودها، کوه‌ها، درخت‌ها و سازه‌های نقشه
            parent.spawn((
                ImageNode::new(minimap_handle),
                Node {
                    width: percent(100),
                    height: percent(100),
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    ..default()
                },
            ));

            // لایه زنده Fog of War روی مینی‌مپ
            parent.spawn((
                ImageNode::new(fog_handle),
                Node {
                    width: percent(100),
                    height: percent(100),
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    ..default()
                },
            ));

            // کادر محدوده دید فعلی دوربین
            parent.spawn((
                MinimapCameraBox,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: px(28.0),
                    height: px(20.0),
                    border: UiRect::all(px(1.5)),
                    ..default()
                },
                BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.80)),
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.05)),
            ));

            // نشانگر زنده اهداف تیراندازی
            for idx in target_dots {
                parent.spawn((
                    MinimapTargetDot { index: idx },
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(6.0),
                        height: px(6.0),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::BLACK),
                    BackgroundColor(Color::srgb(1.0, 0.65, 0.15)),
                    Visibility::Visible,
                ));
            }

            // نشانگر زنده بازیکن (سرباز)
            parent.spawn((
                MinimapSoldierDot,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    top: px(0.0),
                    width: px(9.0),
                    height: px(9.0),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(Color::BLACK),
                BackgroundColor(Color::srgb(1.0, 0.96, 0.35)),
            ));

            // راهنمای بازگشت دوربین به بازیکن
            parent.spawn((
                Text::new("Y: Center Cam"),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgba(0.92, 0.95, 1.0, 0.78)),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(6.0),
                    top: px(4.0),
                    ..default()
                },
            ));
        });
}

fn minimap_interaction_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<GameConfig>,
    chat_state: Res<ChatUiState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    mut demo_session: ResMut<demo_client::ActiveDemoSession>,
    courier_ctrl: Res<CourierControlState>,
    mut inspected: ResMut<InspectedUnit>,
    mut hero_move_target: ResMut<HeroClickMoveTarget>,
    teleport_preview: Res<TeleportPreviewState>,
    mut outgoing: ResMut<ShopOutgoingQueue>,
    mut camera_control: ResMut<CameraControlState>,
) {
    if !chat_state.is_open {
        let wasd_pressed = keyboard.pressed(KeyCode::KeyW)
            || keyboard.pressed(KeyCode::KeyA)
            || keyboard.pressed(KeyCode::KeyS)
            || keyboard.pressed(KeyCode::KeyD);

        if keyboard.just_pressed(KeyCode::KeyY) || keyboard.just_pressed(KeyCode::Home) {
            camera_control.camera_unlocked = false;
            camera_control.free_look_target = None;
        } else if !camera_control.camera_unlocked && wasd_pressed && !camera_control.is_dragging_minimap {
            camera_control.free_look_target = None;
        }
    }

    let Ok(window) = window_query.single() else {
        camera_control.is_pointer_over_minimap = false;
        camera_control.is_dragging_minimap = false;
        return;
    };

    let Some(cursor) = window.cursor_position() else {
        camera_control.is_pointer_over_minimap = false;
        if !mouse_button.pressed(MouseButton::Left) {
            camera_control.is_dragging_minimap = false;
        }
        return;
    };

    let min_x = window.width() - MINIMAP_MARGIN_PX - MINIMAP_WIDTH_PX;
    let max_x = window.width() - MINIMAP_MARGIN_PX;
    let min_y = window.height() - MINIMAP_MARGIN_PX - MINIMAP_HEIGHT_PX;
    let max_y = window.height() - MINIMAP_MARGIN_PX;

    let inside = cursor.x >= min_x && cursor.x <= max_x && cursor.y >= min_y && cursor.y <= max_y;
    camera_control.is_pointer_over_minimap = inside;

    let alt_held = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);
    if inside
        && !alt_held
        && !teleport_preview.active
        && !teleport_preview.wait_left_release_after_confirm
        && mouse_button.just_pressed(MouseButton::Left)
    {
        camera_control.is_dragging_minimap = true;
    }
    if !mouse_button.pressed(MouseButton::Left) {
        camera_control.is_dragging_minimap = false;
    }

    if camera_control.is_dragging_minimap {
        let u = ((cursor.x - min_x) / MINIMAP_WIDTH_PX).clamp(0.0, 1.0);
        let v = ((cursor.y - min_y) / MINIMAP_HEIGHT_PX).clamp(0.0, 1.0);
        let world_x = (u - 0.5) * config.map.map_dimensions.0;
        let world_z = (v - 0.5) * config.map.map_dimensions.1;
        camera_control.free_look_target = Some(Vec3::new(world_x, 0.0, world_z));
    }

    if inside && !chat_state.is_open && mouse_button.just_pressed(MouseButton::Right) {
        let u = ((cursor.x - min_x) / MINIMAP_WIDTH_PX).clamp(0.0, 1.0);
        let v = ((cursor.y - min_y) / MINIMAP_HEIGHT_PX).clamp(0.0, 1.0);
        let world_x = (u - 0.5) * config.map.map_dimensions.0;
        let world_z = (v - 0.5) * config.map.map_dimensions.1;
        let target_pos = Vec3::new(world_x, 0.0, world_z);
        spawn_green_move_arrows(&mut commands, &mut meshes, &mut materials, target_pos);
        if courier_ctrl.selected {
            outgoing.0.push(ClientLobbyMessage::CourierMoveTo { world_pos: target_pos });
        } else {
            *inspected = InspectedUnit::OwnHero;
            hero_move_target.0 = Some(target_pos);
            if demo_session.is_active {
                let ctrl = demo_session.controlled_slot;
                demo_session.slot_move_targets.insert(ctrl, target_pos);
                outgoing.0.push(ClientLobbyMessage::DemoCommand(
                    moba_shared::DemoCommand::SetSlotMoveTarget {
                        slot_index: ctrl,
                        target: Some(target_pos),
                    },
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn minimap_overlay_update_system(
    mut commands: Commands,
    (time, config, render_state, hero_hud): (
        Res<Time>,
        Res<GameConfig>,
        Res<ClientRenderState>,
        Res<LatestHeroSnapshot>,
    ),
    latest_creeps: Res<LatestCreeps>,
    latest_couriers: Res<LatestCouriers>,
    match_flow: Res<ClientMatchFlow>,
    camera_control: Res<CameraControlState>,
    soldier_query: Query<&Transform, With<SoldierMarker>>,
    target_query: Query<&VisualTarget>,
    minimap_root_q: Query<Entity, With<MinimapRoot>>,
    mut soldier_dot_query: Query<
        &mut Node,
        (
            With<MinimapSoldierDot>,
            Without<MinimapTargetDot>,
            Without<MinimapCameraBox>,
            Without<MinimapCreepDot>,
            Without<MinimapCourierDot>,
        ),
    >,
    mut target_dot_query: Query<
        (&MinimapTargetDot, &mut Node, &mut Visibility),
        (
            Without<MinimapSoldierDot>,
            Without<MinimapCameraBox>,
            Without<MinimapCreepDot>,
            Without<MinimapCourierDot>,
        ),
    >,
    mut cam_box_query: Query<
        &mut Node,
        (
            With<MinimapCameraBox>,
            Without<MinimapSoldierDot>,
            Without<MinimapTargetDot>,
            Without<MinimapCreepDot>,
            Without<MinimapCourierDot>,
        ),
    >,
    mut creep_dot_query: Query<
        (Entity, &MinimapCreepDot, &mut Node, &mut BackgroundColor),
        (
            Without<MinimapSoldierDot>,
            Without<MinimapTargetDot>,
            Without<MinimapCameraBox>,
            Without<MinimapCourierDot>,
        ),
    >,
    mut courier_dot_query: Query<
        (Entity, &MinimapCourierDot, &mut Node, &mut BackgroundColor),
        (
            Without<MinimapSoldierDot>,
            Without<MinimapTargetDot>,
            Without<MinimapCameraBox>,
            Without<MinimapCreepDot>,
        ),
    >,
    mut minimap_cache: Local<(f32, HashMap<usize, (bool, bool, Vec3)>)>,
) {
    let (refresh_accum, target_lookup) = &mut *minimap_cache;
    *refresh_accum += time.delta_secs();
    if *refresh_accum < config.performance.minimap_refresh_interval_secs {
        return;
    }
    *refresh_accum = 0.0;

    let soldier_pos = soldier_query
        .single()
        .map(|tf| tf.translation)
        .unwrap_or(render_state.soldier_pos);

    if let Ok(mut dot_node) = soldier_dot_query.single_mut() {
        let uv = world_to_minimap_uv(&config, soldier_pos.x, soldier_pos.z);
        dot_node.left = px(uv.x * MINIMAP_WIDTH_PX - 4.5);
        dot_node.top = px(uv.y * MINIMAP_HEIGHT_PX - 4.5);
    }

    let focus = camera_control.free_look_target.unwrap_or(soldier_pos);
    if let Ok(mut cam_node) = cam_box_query.single_mut() {
        let uv = world_to_minimap_uv(&config, focus.x, focus.z);
        let box_w = 28.0;
        let box_h = 20.0;
        cam_node.left = px((uv.x * MINIMAP_WIDTH_PX - box_w * 0.5).clamp(0.0, MINIMAP_WIDTH_PX - box_w));
        cam_node.top = px((uv.y * MINIMAP_HEIGHT_PX - box_h * 0.5).clamp(0.0, MINIMAP_HEIGHT_PX - box_h));
    }

    target_lookup.clear();
    for vt in &target_query {
        target_lookup.insert(vt.index, (vt.is_dead, vt.is_server_visible, vt.base_pos));
    }
    for (dot, mut node, mut vis) in &mut target_dot_query {
        if let Some(&(is_dead, is_server_visible, base_pos)) = target_lookup.get(&dot.index) {
            if is_dead || !is_server_visible {
                if *vis != Visibility::Hidden {
                    *vis = Visibility::Hidden;
                }
            } else {
                if *vis != Visibility::Visible {
                    *vis = Visibility::Visible;
                }
                let uv = world_to_minimap_uv(&config, base_pos.x, base_pos.z);
                let next_l = px((uv.x * MINIMAP_WIDTH_PX - 3.0).round());
                let next_t = px((uv.y * MINIMAP_HEIGHT_PX - 3.0).round());
                if node.left != next_l {
                    node.left = next_l;
                }
                if node.top != next_t {
                    node.top = next_t;
                }
            }
        }
    }

    // نمایش زنده سربازان لاین (سبز خودی / قرمز دشمن) و کمپ‌های قابل‌مشاهده روی مینی‌مپ
    let my_team = hero_hud.0.team;
    let alive_creeps: HashMap<u64, &CreepSnapshot> = latest_creeps
        .0
        .iter()
        .filter(|c| !c.is_dead && c.is_visible)
        .map(|c| (c.id, c))
        .collect();

    let mut existing_dots = HashSet::new();
    for (ent, dot, mut node, mut bg) in &mut creep_dot_query {
        let Some(&cs) = alive_creeps.get(&dot.creep_id) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        existing_dots.insert(cs.id);
        let uv = world_to_minimap_uv(&config, cs.pos.x, cs.pos.z);
        node.left = px(uv.x * MINIMAP_WIDTH_PX - 2.2);
        node.top = px(uv.y * MINIMAP_HEIGHT_PX - 2.2);
        *bg = if cs.team == my_team {
            Color::srgb(0.20, 0.92, 0.38).into()
        } else if cs.team == TeamId::Neutral {
            Color::srgb(0.98, 0.62, 0.16).into()
        } else {
            Color::srgb(0.95, 0.22, 0.22).into()
        };
    }

    if let Ok(root_ent) = minimap_root_q.single() {
        for cs in alive_creeps.values() {
            if existing_dots.contains(&cs.id) {
                continue;
            }
            let uv = world_to_minimap_uv(&config, cs.pos.x, cs.pos.z);
            let dot_col = if cs.team == my_team {
                Color::srgb(0.20, 0.92, 0.38)
            } else if cs.team == TeamId::Neutral {
                Color::srgb(0.98, 0.62, 0.16)
            } else {
                Color::srgb(0.95, 0.22, 0.22)
            };
            commands.entity(root_ent).with_children(|parent| {
                parent.spawn((
                    MinimapCreepDot { creep_id: cs.id },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(uv.x * MINIMAP_WIDTH_PX - 2.2),
                        top: px(uv.y * MINIMAP_HEIGHT_PX - 2.2),
                        width: px(4.5),
                        height: px(4.5),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(dot_col),
                ));
            });
        }
    }

    // نمایش Courierهای زنده و قابل‌مشاهده روی مینی‌مپ
    let my_slot = match_flow.your_slot;
    let alive_couriers: HashMap<usize, &CourierSnapshot> = latest_couriers
        .0
        .iter()
        .filter(|c| !c.is_dead && c.is_visible)
        .map(|c| (c.owner_slot, c))
        .collect();
    let mut existing_cour_dots = HashSet::new();
    for (ent, cdot, mut node, mut bg) in &mut courier_dot_query {
        let Some(&cs) = alive_couriers.get(&cdot.owner_slot) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        existing_cour_dots.insert(cdot.owner_slot);
        let uv = world_to_minimap_uv(&config, cs.pos.x, cs.pos.z);
        node.left = px(uv.x * MINIMAP_WIDTH_PX - 3.5);
        node.top = px(uv.y * MINIMAP_HEIGHT_PX - 3.5);
        bg.0 = if Some(cs.owner_slot) == my_slot {
            Color::srgb(0.20, 0.92, 1.0)
        } else if cs.team == my_team {
            Color::srgb(0.25, 0.92, 0.45)
        } else {
            Color::srgb(0.98, 0.25, 0.25)
        };
    }
    if let Ok(root_ent) = minimap_root_q.single() {
        for (&owner_slot, &cs) in &alive_couriers {
            if existing_cour_dots.contains(&owner_slot) {
                continue;
            }
            let uv = world_to_minimap_uv(&config, cs.pos.x, cs.pos.z);
            let col = if Some(owner_slot) == my_slot {
                Color::srgb(0.20, 0.92, 1.0)
            } else if cs.team == my_team {
                Color::srgb(0.25, 0.92, 0.45)
            } else {
                Color::srgb(0.98, 0.25, 0.25)
            };
            commands.entity(root_ent).with_children(|p| {
                p.spawn((
                    MinimapCourierDot { owner_slot },
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(uv.x * MINIMAP_WIDTH_PX - 3.5),
                        top: px(uv.y * MINIMAP_HEIGHT_PX - 3.5),
                        width: px(7.0),
                        height: px(7.0),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(2.0)),
                        ..default()
                    },
                    BorderColor::all(Color::BLACK),
                    BackgroundColor(col),
                ));
            });
        }
    }
}


fn minimap_remote_heroes_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    hero_hud: Res<LatestHeroSnapshot>,
    remote_players: Res<LatestRemotePlayers>,
    match_flow: Res<ClientMatchFlow>,
    minimap_root_q: Query<Entity, With<MinimapRoot>>,
    mut hero_dot_query: Query<(Entity, &MinimapRemoteHeroDot, &mut Node, &mut BackgroundColor)>,
) {
    if !match_flow.is_in_game() {
        for (ent, _, _, _) in &hero_dot_query {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let my_team = hero_hud.0.team;
    let visible_remotes: HashMap<usize, &RemotePlayerSnapshot> = remote_players
        .0
        .iter()
        .filter(|rp| !rp.is_dead && (rp.team == my_team || rp.is_visible))
        .map(|rp| (rp.slot_index, rp))
        .collect();

    let mut existing = HashSet::new();
    for (ent, dot, mut node, mut bg) in &mut hero_dot_query {
        let Some(&rp) = visible_remotes.get(&dot.slot_index) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        existing.insert(rp.slot_index);
        let uv = world_to_minimap_uv(&config, rp.pos.x, rp.pos.z);
        node.left = px(uv.x * MINIMAP_WIDTH_PX - 4.5);
        node.top = px(uv.y * MINIMAP_HEIGHT_PX - 4.5);
        bg.0 = if rp.team == my_team {
            Color::srgb(0.18, 0.96, 0.42)
        } else {
            Color::srgb(0.98, 0.22, 0.22)
        };
    }

    if let Ok(root_ent) = minimap_root_q.single() {
        for (&slot_index, &rp) in &visible_remotes {
            if existing.contains(&slot_index) {
                continue;
            }
            let uv = world_to_minimap_uv(&config, rp.pos.x, rp.pos.z);
            let col = if rp.team == my_team {
                Color::srgb(0.18, 0.96, 0.42)
            } else {
                Color::srgb(0.98, 0.22, 0.22)
            };
            commands.entity(root_ent).with_children(|p| {
                p.spawn((
                    MinimapRemoteHeroDot { slot_index },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(uv.x * MINIMAP_WIDTH_PX - 4.5),
                        top: px(uv.y * MINIMAP_HEIGHT_PX - 4.5),
                        width: px(9.0),
                        height: px(9.0),
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::BLACK),
                    BackgroundColor(col),
                ));
            });
        }
    }
}

fn bake_minimap_image(config: &GameConfig) -> Image {
    let w = MINIMAP_TEX_W as usize;
    let h = MINIMAP_TEX_H as usize;
    let mut pixels = vec![0u8; w * h * 4];

    let map_w = config.map.map_dimensions.0.max(1.0);
    let map_h = config.map.map_dimensions.1.max(1.0);
    let px_per_unit_x = (w as f32) / map_w;
    let px_per_unit_z = (h as f32) / map_h;

    let to_px = |wx: f32, wz: f32| -> (f32, f32) {
        (
            (wx / map_w + 0.5) * (w as f32),
            (wz / map_h + 0.5) * (h as f32),
        )
    };

    let put_pixel = |buf: &mut [u8], x: i32, y: i32, rgba: [u8; 4]| {
        if x >= 0 && x < w as i32 && y >= 0 && y < h as i32 {
            let idx = ((y as usize) * w + (x as usize)) * 4;
            let a = rgba[3] as f32 / 255.0;
            let inv_a = 1.0 - a;
            buf[idx] = (buf[idx] as f32 * inv_a + rgba[0] as f32 * a).round() as u8;
            buf[idx + 1] = (buf[idx + 1] as f32 * inv_a + rgba[1] as f32 * a).round() as u8;
            buf[idx + 2] = (buf[idx + 2] as f32 * inv_a + rgba[2] as f32 * a).round() as u8;
            buf[idx + 3] = 255;
        }
    };

    // پس‌زمینه دره و ابرهای حاشیه نقشه
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            pixels[idx] = 20;
            pixels[idx + 1] = 24;
            pixels[idx + 2] = 30;
            pixels[idx + 3] = 255;
        }
    }

    let rgb_to_u8 = |c: (f32, f32, f32), boost: f32, alpha: u8| -> [u8; 4] {
        [
            ((c.0 * boost).clamp(0.0, 1.0) * 255.0) as u8,
            ((c.1 * boost).clamp(0.0, 1.0) * 255.0) as u8,
            ((c.2 * boost).clamp(0.0, 1.0) * 255.0) as u8,
            alpha,
        ]
    };

    let draw_rotated_rect = |buf: &mut [u8], cx: f32, cz: f32, sx: f32, sz: f32, yaw_deg: f32, rgba: [u8; 4]| {
        let (pcx, pcz) = to_px(cx, cz);
        let hx = (sx * 0.5) * px_per_unit_x;
        let hz = (sz * 0.5) * px_per_unit_z;
        let bound = (hx * hx + hz * hz).sqrt().ceil() as i32 + 1;
        let rad = yaw_deg.to_radians();
        let cos_a = rad.cos();
        let sin_a = rad.sin();

        let min_x = (pcx as i32 - bound).max(0);
        let max_x = (pcx as i32 + bound).min(w as i32 - 1);
        let min_y = (pcz as i32 - bound).max(0);
        let max_y = (pcz as i32 + bound).min(h as i32 - 1);

        for py in min_y..=max_y {
            for px_i in min_x..=max_x {
                let dx = (px_i as f32 + 0.5) - pcx;
                let dy = (py as f32 + 0.5) - pcz;
                let lx = dx * cos_a - dy * sin_a;
                let ly = dx * sin_a + dy * cos_a;
                if lx.abs() <= hx && ly.abs() <= hz {
                    put_pixel(buf, px_i, py, rgba);
                }
            }
        }
    };

    let draw_rotated_ellipse = |buf: &mut [u8], cx: f32, cz: f32, sx: f32, sz: f32, yaw_deg: f32, rgba: [u8; 4]| {
        let (pcx, pcz) = to_px(cx, cz);
        let hx = (sx * 0.5 * px_per_unit_x).max(1.0);
        let hz = (sz * 0.5 * px_per_unit_z).max(1.0);
        let bound = hx.max(hz).ceil() as i32 + 1;
        let rad = yaw_deg.to_radians();
        let cos_a = rad.cos();
        let sin_a = rad.sin();

        let min_x = (pcx as i32 - bound).max(0);
        let max_x = (pcx as i32 + bound).min(w as i32 - 1);
        let min_y = (pcz as i32 - bound).max(0);
        let max_y = (pcz as i32 + bound).min(h as i32 - 1);

        for py in min_y..=max_y {
            for px_i in min_x..=max_x {
                let dx = (px_i as f32 + 0.5) - pcx;
                let dy = (py as f32 + 0.5) - pcz;
                let lx = (dx * cos_a - dy * sin_a) / hx;
                let ly = (dx * sin_a + dy * cos_a) / hz;
                if lx * lx + ly * ly <= 1.0 {
                    put_pixel(buf, px_i, py, rgba);
                }
            }
        }
    };

    let draw_circle = |buf: &mut [u8], cx: f32, cz: f32, radius_px: f32, rgba: [u8; 4]| {
        let (pcx, pcz) = to_px(cx, cz);
        let r = radius_px.max(1.0);
        let ri = r.ceil() as i32 + 1;
        for py in (pcz as i32 - ri)..=(pcz as i32 + ri) {
            for px_i in (pcx as i32 - ri)..=(pcx as i32 + ri) {
                let dx = (px_i as f32 + 0.5) - pcx;
                let dy = (py as f32 + 0.5) - pcz;
                if dx * dx + dy * dy <= r * r {
                    put_pixel(buf, px_i, py, rgba);
                }
            }
        }
    };

    let draw_segment = |buf: &mut [u8], ax: f32, az: f32, bx: f32, bz: f32, half_width_px: f32, rgba: [u8; 4]| {
        let (pax, paz) = to_px(ax, az);
        let (pbx, pbz) = to_px(bx, bz);
        let hw = half_width_px.max(1.0);
        let pad = hw.ceil() as i32 + 1;
        let min_x = (pax.min(pbx) as i32 - pad).max(0);
        let max_x = (pax.max(pbx) as i32 + pad).min(w as i32 - 1);
        let min_y = (paz.min(pbz) as i32 - pad).max(0);
        let max_y = (paz.max(pbz) as i32 + pad).min(h as i32 - 1);

        let abx = pbx - pax;
        let aby = pbz - paz;
        let ab_len_sq = abx * abx + aby * aby;

        for py in min_y..=max_y {
            for px_i in min_x..=max_x {
                let ppx = px_i as f32 + 0.5;
                let ppy = py as f32 + 0.5;
                let t = if ab_len_sq > 1e-4 {
                    (((ppx - pax) * abx + (ppy - paz) * aby) / ab_len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = pax + abx * t;
                let cy = paz + aby * t;
                let dx = ppx - cx;
                let dy = ppy - cy;
                if dx * dx + dy * dy <= hw * hw {
                    put_pixel(buf, px_i, py, rgba);
                }
            }
        }
    };

    // ۱. پلتفرم‌های زمین و پایگاه‌ها (تفکیک رنگی چمن سمت چپ و پاییزی سمت راست روی مینی‌مپ)
    for plat in &config.map.terrains {
        if plat.id == "terrain_center_mid_strip" {
            let left_col = rgb_to_u8(config.map.biome.left_ground_primary_rgb, 1.20, 255);
            let right_col = rgb_to_u8(config.map.biome.right_ground_primary_rgb, 1.18, 255);
            let river_col = rgb_to_u8(config.map.canyon.water_color_rgb, 1.35, 255);
            for py in 0..h as i32 {
                let wz = (py as f32 / h as f32 - 0.5) * map_h;
                for px in 0..w as i32 {
                    let wx = (px as f32 / w as f32 - 0.5) * map_w;
                    let col = if moba_shared::canyon_edge_distance(&config.map.canyon, wx, wz) > 0.0 {
                        river_col
                    } else if moba_shared::is_left_of_river(&config.map.canyon, wx, wz) {
                        left_col
                    } else {
                        right_col
                    };
                    put_pixel(&mut pixels, px, py, col);
                }
            }
            continue;
        }
        let boost = if plat.elevation_tier >= 2 { 1.35 } else { 1.15 };
        let col = rgb_to_u8(plat.color_rgb, boost, 255);
        let loc = plat.model_transform.location;
        let scl = plat.model_transform.scale;
        draw_rotated_rect(&mut pixels, loc.0, loc.2, plat.size.0 * scl.0, plat.size.2 * scl.2, plat.model_transform.rotation.1, col);
    }

    // ۲. برکه‌ها و جویبارها
    for seg in &config.map.river_segments {
        let col = rgb_to_u8(seg.color_rgb, 1.45, 235);
        let loc = seg.model_transform.location;
        let scl = seg.model_transform.scale;
        draw_rotated_ellipse(&mut pixels, loc.0, loc.2, seg.size.0 * scl.0, seg.size.2 * scl.2, seg.model_transform.rotation.1, col);
    }

    // ۳. مسیرهای ۳ لاین اصلی (Top, Mid, Bot)
    for lane in &config.map.lanes {
        let border_col = rgb_to_u8(lane.color_rgb, 0.72, 255);
        let road_col = rgb_to_u8(lane.color_rgb, 1.28, 255);
        let hw = lane.width * 0.5 * px_per_unit_x;
        for seg_idx in 0..lane.waypoints.len().saturating_sub(1) {
            let a = lane.waypoints[seg_idx];
            let b = lane.waypoints[seg_idx + 1];
            draw_segment(&mut pixels, a.0, a.2, b.0, b.2, hw + 1.2, border_col);
        }
        for seg_idx in 0..lane.waypoints.len().saturating_sub(1) {
            let a = lane.waypoints[seg_idx];
            let b = lane.waypoints[seg_idx + 1];
            draw_segment(&mut pixels, a.0, a.2, b.0, b.2, hw, road_col);
        }
    }

    // ۴. رمپ‌ها و پلکان‌های سنگی
    for ramp in &config.map.ramps {
        let col = rgb_to_u8(ramp.color_rgb, 1.35, 255);
        let loc = ramp.model_transform.location;
        let scl = ramp.model_transform.scale;
        draw_rotated_rect(
            &mut pixels,
            loc.0,
            loc.2,
            ramp.size.0 * scl.0,
            ramp.size.2 * scl.2,
            ramp.model_transform.rotation.1,
            col,
        );
    }

    // ۵. میدان باستانی مرکز نقشه
    let bridge = &config.map.center_bridge;
    let bridge_loc = bridge.model_transform.location;
    let bridge_s = bridge.model_transform.scale.0.max(bridge.model_transform.scale.2);
    let bridge_r = bridge.outer_radius * bridge_s * px_per_unit_x;
    draw_circle(
        &mut pixels,
        bridge_loc.0,
        bridge_loc.2,
        bridge_r + 1.5,
        [60, 58, 52, 255],
    );
    draw_circle(
        &mut pixels,
        bridge_loc.0,
        bridge_loc.2,
        bridge_r,
        rgb_to_u8(bridge.color_rgb, 1.25, 255),
    );
    draw_circle(
        &mut pixels,
        bridge_loc.0,
        bridge_loc.2,
        4.6 * px_per_unit_x,
        [55, 215, 235, 255],
    );

    // ۵-ب. غار روشان روی مینی‌مپ
    if config.map.roshan_pit.enabled {
        let pit = &config.map.roshan_pit;
        let pit_loc = pit.model_transform.location;
        let pit_r = pit.outer_radius * px_per_unit_x;
        draw_circle(&mut pixels, pit_loc.0, pit_loc.2, pit_r, [76, 72, 66, 255]);
        draw_circle(
            &mut pixels,
            pit_loc.0,
            pit_loc.2,
            pit.inner_radius * px_per_unit_x,
            [48, 44, 40, 255],
        );
    }

    // ۶. آبشارها
    for wf in &config.map.waterfalls {
        let loc = wf.model_transform.location;
        let scl = wf.model_transform.scale;
        draw_rotated_rect(
            &mut pixels,
            loc.0,
            loc.2,
            wf.size.0 * scl.0,
            (wf.size.2 * scl.2).max(2.0),
            wf.model_transform.rotation.1,
            [140, 240, 255, 245],
        );
    }

    // ۷. کوه‌ها و دیوارهای سنگی
    for mtn in &config.map.mountains {
        let loc = mtn.model_transform.location;
        let scl = mtn.model_transform.scale;
        let sx = mtn.size.0 * scl.0;
        let sz = mtn.size.2 * scl.2;
        draw_rotated_rect(
            &mut pixels,
            loc.0,
            loc.2,
            sx + 1.5,
            sz + 1.5,
            mtn.model_transform.rotation.1,
            [32, 34, 38, 255],
        );
        draw_rotated_rect(
            &mut pixels,
            loc.0,
            loc.2,
            sx,
            sz,
            mtn.model_transform.rotation.1,
            rgb_to_u8(mtn.color_rgb, 1.25, 255),
        );
    }

    // ۸. موانع تاکتیکی و خرابه‌ها (Obstacles)
    for obs in &config.obstacles {
        let loc = obs.model_transform.location;
        let scl = obs.model_transform.scale;
        draw_rotated_rect(
            &mut pixels,
            loc.0,
            loc.2,
            (obs.size.0 * scl.0).max(2.0),
            (obs.size.2 * scl.2).max(2.0),
            obs.model_transform.rotation.1,
            rgb_to_u8(obs.color_rgb, 1.4, 255),
        );
    }

    // ۹. درختان جنگل
    for tree in &config.map.trees {
        let loc = tree.model_transform.location;
        let ts = tree.model_transform.scale.0.max(tree.model_transform.scale.2);
        let tr = (tree.canopy_radius * ts * px_per_unit_x).max(2.2);
        draw_circle(&mut pixels, loc.0, loc.2, tr + 0.9, [18, 32, 18, 240]);
        draw_circle(
            &mut pixels,
            loc.0,
            loc.2,
            tr,
            rgb_to_u8(tree.canopy_color_rgb, 1.35, 255),
        );
    }

    // ۱۰. چشمه‌های پایگاه (Fountains)
    for ftn in &config.map.fountains {
        let loc = ftn.model_transform.location;
        let fs = ftn.model_transform.scale.0.max(ftn.model_transform.scale.2);
        let fr = (ftn.outer_radius * fs * px_per_unit_x).max(4.0);
        let col = if ftn.team == TeamId::Dawn {
            [50, 235, 195, 255]
        } else {
            [245, 85, 70, 255]
        };
        draw_circle(&mut pixels, loc.0, loc.2, fr + 1.2, [255, 255, 255, 210]);
        draw_circle(&mut pixels, loc.0, loc.2, fr, col);
    }

    // ۱۰-ب. باراکس‌ها (Barracks)
    for bar in &config.map.barracks {
        let loc = bar.model_transform.location;
        let col = if bar.team == TeamId::Dawn {
            [40, 210, 165, 255]
        } else {
            [235, 70, 60, 255]
        };
        draw_rotated_rect(&mut pixels, loc.0, loc.2, bar.size.0 + 1.4, bar.size.2 + 1.4, 0.0, [15, 18, 22, 255]);
        draw_rotated_rect(&mut pixels, loc.0, loc.2, bar.size.0, bar.size.2, 0.0, col);
    }

    // ۱۱. برج‌های دفاعی (Turrets)
    for tur in &config.map.turrets {
        let loc = tur.model_transform.location;
        let col = if tur.team == TeamId::Dawn {
            [45, 235, 175, 255]
        } else {
            [245, 75, 65, 255]
        };
        draw_circle(&mut pixels, loc.0, loc.2, 4.5, [15, 18, 22, 255]);
        draw_circle(&mut pixels, loc.0, loc.2, 3.3, col);
        draw_circle(&mut pixels, loc.0, loc.2, 1.3, [255, 255, 255, 255]);
    }

    // ۱۱-ب. جایگاه ۳۰ کمپ جنگلی (Neutral Camps)
    for camp in &config.neutral_camps.camps {
        draw_circle(&mut pixels, camp.center.0, camp.center.2, 4.0, [18, 16, 12, 235]);
        draw_circle(&mut pixels, camp.center.0, camp.center.2, 2.7, [245, 185, 48, 255]);
    }

    // ۱۲. ساختمان‌های باستانی (Ancients)
    for anc in &config.map.ancients {
        let loc = anc.model_transform.location;
        let col = if anc.team == TeamId::Dawn {
            [40, 255, 185, 255]
        } else {
            [255, 65, 55, 255]
        };
        draw_circle(&mut pixels, loc.0, loc.2, 8.2, [15, 18, 22, 255]);
        draw_circle(&mut pixels, loc.0, loc.2, 6.6, col);
        draw_circle(&mut pixels, loc.0, loc.2, 2.8, [255, 255, 255, 255]);
    }

    Image::new(
        Extent3d {
            width: MINIMAP_TEX_W,
            height: MINIMAP_TEX_H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}


// -----------------------------------------------------------------------------
// سیستم Fog of War (شبیه Dota 2) و شفاف‌سازی آبجکت‌های مسدودکننده دید دوربین
// -----------------------------------------------------------------------------

fn init_fog_of_war(config: &GameConfig, images: &mut Assets<Image>) -> FogOfWarState {
    let hero_team = config.active_hero(0).team;
    let shared = SharedFogOfWar::from_config(config, hero_team);
    let total = FOW_GRID_W * FOW_GRID_H;

    let mut img = Image::new_fill(
        Extent3d {
            width: FOW_GRID_W as u32,
            height: FOW_GRID_H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[10, 16, 28, 220],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::linear();
    let fog_image = images.add(img);

    FogOfWarState {
        shared,
        alpha_grid: vec![config.map.fog_unexplored_alpha; total],
        blurred_target: vec![config.map.fog_unexplored_alpha; total],
        blur_scratch: vec![config.map.fog_unexplored_alpha; total],
        clear_mask: vec![false; total],
        target_dirty: true,
        is_fading: true,
        fog_image,
    }
}

fn fog_of_war_update_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    mut fow: ResMut<FogOfWarState>,
    mut images: ResMut<Assets<Image>>,
) {
    let dt = time.delta_secs().min(0.1);
    if dt <= 1e-5 {
        return;
    }

    if !fow.target_dirty && !fow.is_fading {
        return;
    }

    let total = FOW_GRID_W * FOW_GRID_H;
    if fow.target_dirty {
        let exp_a = config.map.fog_explored_alpha;
        let unexp_a = config.map.fog_unexplored_alpha;
        // ۱. تبدیل شبکه باینری دقیق سرور به آلفای هدف بدون نشت تاریکی به داخل ناحیه قابل‌دیدن (بدون تخصیص Vec جدید)
        for gz in 0..FOW_GRID_H {
            for gx in 0..FOW_GRID_W {
                let idx = gz * FOW_GRID_W + gx;
                let mut vis = fow.shared.visible_now[idx];
                if !vis && gx > 0 && gx + 1 < FOW_GRID_W && gz > 0 && gz + 1 < FOW_GRID_H {
                    let vis_neighbors = fow.shared.visible_now[idx - 1] as u8
                        + fow.shared.visible_now[idx + 1] as u8
                        + fow.shared.visible_now[idx - FOW_GRID_W] as u8
                        + fow.shared.visible_now[idx + FOW_GRID_W] as u8;
                    if vis_neighbors >= 3 {
                        vis = true;
                    }
                }
                fow.clear_mask[idx] = vis;
                fow.blurred_target[idx] = if vis {
                    0.0
                } else if fow.shared.explored[idx] {
                    exp_a
                } else {
                    unexp_a
                };
            }
        }

        // ۲. بلور فضایی نرم صرفاً به سمت بیرون مرز دید (Outward-Only Feathering)
        for _ in 0..config.map.fog_blur_passes {
            for gz in 0..FOW_GRID_H {
                let row = gz * FOW_GRID_W;
                for gx in 0..FOW_GRID_W {
                    let l = fow.blurred_target[row + gx.saturating_sub(1)];
                    let c = fow.blurred_target[row + gx];
                    let r = fow.blurred_target[row + (gx + 1).min(FOW_GRID_W - 1)];
                    fow.blur_scratch[row + gx] = l * 0.25 + c * 0.5 + r * 0.25;
                }
            }
            for gz in 0..FOW_GRID_H {
                let up_z = gz.saturating_sub(1);
                let dn_z = (gz + 1).min(FOW_GRID_H - 1);
                for gx in 0..FOW_GRID_W {
                    let idx = gz * FOW_GRID_W + gx;
                    if fow.clear_mask[idx] {
                        fow.blurred_target[idx] = 0.0;
                    } else {
                        let u = fow.blur_scratch[up_z * FOW_GRID_W + gx];
                        let c = fow.blur_scratch[idx];
                        let d = fow.blur_scratch[dn_z * FOW_GRID_W + gx];
                        fow.blurred_target[idx] = u * 0.25 + c * 0.5 + d * 0.25;
                    }
                }
            }
        }
        fow.target_dirty = false;
        fow.is_fading = true;
    }

    // ۳. نرم‌سازی زمانی پیوسته (Exponential Smoothing)؛ فقط در صورت تغییر واقعی تکسچر GPU آپلود می‌شود
    let blend = (1.0 - (-config.map.fog_fade_speed * dt).exp()).clamp(0.0, 1.0);
    let mut any_changed = false;
    for i in 0..total {
        let target = fow.blurred_target[i];
        let cur = fow.alpha_grid[i];
        let diff = target - cur;
        if diff.abs() > 0.0015 {
            fow.alpha_grid[i] = (cur + diff * blend).clamp(0.0, 0.96);
            any_changed = true;
        } else if cur != target {
            fow.alpha_grid[i] = target;
            any_changed = true;
        }
    }

    if !any_changed {
        fow.is_fading = false;
        return;
    }

    let fog_handle = fow.fog_image.clone();
    let Some(mut img) = images.get_mut(&fog_handle) else {
        return;
    };
    let Some(ref mut data) = img.data else {
        return;
    };

    for idx in 0..total {
        let a = fow.alpha_grid[idx];
        let p = idx * 4;
        if fow.shared.explored[idx] {
            data[p] = 12;
            data[p + 1] = 20;
            data[p + 2] = 36;
        } else {
            data[p] = 6;
            data[p + 1] = 10;
            data[p + 2] = 18;
        }
        data[p + 3] = (a.clamp(0.0, 0.96) * 255.0) as u8;
    }
}

fn segment_intersects_aabb(seg_a: Vec3, seg_b: Vec3, center: Vec3, half: Vec3, rot: Quat) -> bool {
    let inv_rot = rot.inverse();
    let la = inv_rot * (seg_a - center);
    let lb = inv_rot * (seg_b - center);
    let dir = lb - la;

    let mut t_min = 0.0_f32;
    let mut t_max = 1.0_f32;

    for axis in 0..3 {
        let o = la[axis];
        let d = dir[axis];
        let h = half[axis];
        if d.abs() < 1e-5 {
            if o < -h || o > h {
                return false;
            }
        } else {
            let inv_d = 1.0 / d;
            let mut t1 = (-h - o) * inv_d;
            let mut t2 = (h - o) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return false;
            }
        }
    }
    true
}

fn optimize_tree_shadows_system(
    mut commands: Commands,
    mut tree_query: Query<(Entity, &mut TreeVisualMarker), Without<MountainVisualMarker>>,
    mut mountain_query: Query<(Entity, &mut MountainVisualMarker), Without<TreeVisualMarker>>,
    children_query: Query<&Children>,
    mesh_query: Query<Option<&MeshMaterial3d<StandardMaterial>>, With<Mesh3d>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut tuned_tree_mats: Local<std::collections::HashSet<AssetId<StandardMaterial>>>,
) {
    // درخت‌ها سایه واقعی می‌اندازند و متریال‌های glTF آن‌ها برای نورپردازی طبیعی شاخ‌وبرگ بهینه‌سازی می‌شوند
    for (tree_ent, mut marker) in &mut tree_query {
        if marker.shadows_optimized {
            continue;
        }
        let mut found_mesh = false;
        let mut tune_mat = |mat_opt: Option<&MeshMaterial3d<StandardMaterial>>| {
            let Some(mat_h) = mat_opt else { return };
            let mat_id = mat_h.0.id();
            if !tuned_tree_mats.insert(mat_id) {
                return;
            }
            if let Some(mut mat) = materials.get_mut(mat_id) {
                // جلوگیری از بی‌روح شدن درخت در صورت وجود KHR_materials_unlit در فایل glb
                mat.unlit = false;
                mat.metallic = 0.0;
                mat.perceptual_roughness = mat.perceptual_roughness.max(0.78);
                mat.reflectance = mat.reflectance.min(0.24);
                // تبدیل Blend برگ‌ها به Mask برای انداختن سایه تمیز و جلوگیری از خطای عمق
                let is_foliage_alpha = matches!(
                    mat.alpha_mode,
                    AlphaMode::Blend | AlphaMode::Premultiplied | AlphaMode::Mask(_)
                );
                if is_foliage_alpha {
                    mat.alpha_mode = AlphaMode::Mask(0.45);
                    mat.double_sided = true;
                    mat.cull_mode = None;
                    // عبور نرم نور خورشید از میان برگ‌ها برای حس زنده و طبیعی
                    mat.diffuse_transmission = mat.diffuse_transmission.max(0.18);
                }
            }
        };

        if let Ok(mat_opt) = mesh_query.get(tree_ent) {
            commands.entity(tree_ent).remove::<NotShadowCaster>();
            tune_mat(mat_opt);
            found_mesh = true;
        }
        for desc in children_query.iter_descendants(tree_ent) {
            if let Ok(mat_opt) = mesh_query.get(desc) {
                commands.entity(desc).remove::<NotShadowCaster>();
                tune_mat(mat_opt);
                found_mesh = true;
            }
        }
        if found_mesh {
            marker.shadows_optimized = true;
        }
    }
    for (mtn_ent, mut marker) in &mut mountain_query {
        if marker.shadows_optimized {
            continue;
        }
        let mut found_mesh = false;
        if mesh_query.contains(mtn_ent) {
            commands.entity(mtn_ent).insert(NotShadowCaster);
            found_mesh = true;
        }
        for desc in children_query.iter_descendants(mtn_ent) {
            if mesh_query.contains(desc) {
                commands.entity(desc).insert(NotShadowCaster);
                found_mesh = true;
            }
        }
        if found_mesh {
            marker.shadows_optimized = true;
        }
    }
}

fn occlusion_transparency_system(
    mut commands: Commands,
    time: Res<Time>,
    render_state: Res<ClientRenderState>,
    camera_query: Query<&GlobalTransform, With<MobaCamera>>,
    config: Res<GameConfig>,
    mut occludable_query: Query<(Entity, &GlobalTransform, &mut VisionOccludable, Has<RoshanPitVisualRoot>)>,
    children_query: Query<&Children>,
    mut mat_mesh_query: Query<(
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&MeshMaterial3d<OcclusionEdgeMaterial>>,
        Option<&mut OccludedMaterialState>,
    )>,
    materials: Res<Assets<StandardMaterial>>,
    mut edge_materials: ResMut<Assets<OcclusionEdgeMaterial>>,
    mut terrain_cutout_query: Query<
        (
            Entity,
            Option<&MeshMaterial3d<StandardMaterial>>,
            Option<&mut CanyonTerrainCutoutState>,
        ),
        With<CanyonTerrainVisualMarker>,
    >,
    mut terrain_cutout_materials: ResMut<Assets<TerrainCutoutMaterial>>,
) {
    let Ok(cam_gtf) = camera_query.single() else {
        return;
    };
    let cam_pos = cam_gtf.translation();
    let hero_focus = render_state.soldier_pos + Vec3::Y * 1.1;
    let cam_to_hero = hero_focus - cam_pos;
    let cam_to_hero_dist = cam_to_hero.length();
    // پرتو کمی پیش از بدن هیرو متوقف می‌شود تا وقتی هیرو جلوی آبجکت است هرگز محو نشود
    let ray_end = if cam_to_hero_dist > 1.2 {
        cam_pos + cam_to_hero * ((cam_to_hero_dist - 0.75) / cam_to_hero_dist)
    } else {
        hero_focus
    };

    let dt = time.delta_secs();
    let now_secs = time.elapsed_secs();
    let fade_speed = (config.camera.occlusion_fade_speed * dt).clamp(0.08, 1.0);
    let edge_rgb = config.camera.occlusion_edge_color_rgb;
    let edge_emissive = config.camera.occlusion_edge_emissive;
    let edge_color = Vec4::new(
        edge_rgb.0 * edge_emissive,
        edge_rgb.1 * edge_emissive,
        edge_rgb.2 * edge_emissive,
        config.camera.occlusion_edge_power,
    );

    let hero_in_roshan_pit = is_point_in_roshan_pit_circle(
        &config.map.roshan_pit,
        render_state.soldier_pos.x,
        render_state.soldier_pos.z,
        config.map.roshan_pit.outer_radius,
    );

    for (root_entity, root_gtf, mut occ, is_roshan_pit) in &mut occludable_query {
        let (scale, rot, center) = root_gtf.to_scale_rotation_translation();
        let tight_half = Vec3::new(
            occ.half_extents.x * scale.x.abs() * 0.88,
            occ.half_extents.y * scale.y.abs() + 0.25,
            occ.half_extents.z * scale.z.abs() * 0.88,
        );

        let is_blocking = if is_roshan_pit {
            hero_in_roshan_pit
        } else {
            segment_intersects_aabb(cam_pos, ray_end, center, tight_half, rot)
        };
        if !is_blocking && !occ.is_faded {
            continue;
        }

        let mut any_still_faded = false;

        let mut process_entity = |ent: Entity| {
            let Ok((std_mat_opt, edge_mat_opt, state_opt)) = mat_mesh_query.get_mut(ent) else {
                return;
            };

            if let Some(mut state) = state_opt {
                let goal = if is_blocking { 1.0_f32 } else { 0.0_f32 };
                state.progress = state.progress + (goal - state.progress) * fade_speed;

                if !is_blocking && state.progress <= 0.025 {
                    // بازگردانی Handle اصلی اشتراکی برای حفظ کامل GPU Instancing
                    let orig = state.original_handle.clone();
                    commands
                        .entity(ent)
                        .remove::<MeshMaterial3d<OcclusionEdgeMaterial>>()
                        .remove::<OccludedMaterialState>()
                        .insert(MeshMaterial3d(orig));
                } else {
                    any_still_faded = true;
                    let _ = edge_mat_opt;
                    if let Some(mut mat) = edge_materials.get_mut(&state.edge_handle) {
                            mat.uniforms.edge_color = edge_color;
                            mat.uniforms.params = Vec4::new(
                                state.progress,
                                config.camera.occlusion_edge_threshold,
                                now_secs,
                                0.0,
                            );
                        mat.uniforms.camera_pos = Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0);
                    }
                }
            } else if is_blocking {
                if let Some(std_comp) = std_mat_opt {
                    if let Some(orig_mat) = materials.get(&std_comp.0) {
                        let lin = orig_mat.base_color.to_linear();
                        let init_progress = fade_speed;
                        let edge_handle = edge_materials.add(OcclusionEdgeMaterial {
                            uniforms: OcclusionEdgeUniforms {
                                base_color: Vec4::new(lin.red, lin.green, lin.blue, lin.alpha),
                                edge_color,
                                params: Vec4::new(
                                    init_progress,
                                    config.camera.occlusion_edge_threshold,
                                    now_secs,
                                    0.0,
                                ),
                                camera_pos: Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0),
                            },
                        });
                        let orig_handle = std_comp.0.clone();
                        commands
                            .entity(ent)
                            .remove::<MeshMaterial3d<StandardMaterial>>()
                            .insert((
                                MeshMaterial3d(edge_handle.clone()),
                                OccludedMaterialState {
                                    original_handle: orig_handle,
                                    edge_handle,
                                    progress: init_progress,
                                },
                            ));
                        any_still_faded = true;
                    }
                }
            }
        };

        process_entity(root_entity);
        for desc in children_query.iter_descendants(root_entity) {
            process_entity(desc);
        }

        occ.is_faded = is_blocking || any_still_faded;
    }

    // برش موضعی زمین بازی (دیواره دره) هنگام قرار گرفتن هیرو در دره پشت دیواره
    let mut terrain_blocking = false;
    if config.map.canyon.enabled && config.map.canyon.occlusion_fade_enabled && hero_focus.y < config.map.canyon.water_y + 3.5 {
        for i in 2..=16 {
            let t = (i as f32) / 16.0;
            let p = cam_pos.lerp(ray_end, t);
            let terrain_h = moba_shared::canyon_sample_height(&config.map.canyon, p.x, p.z);
            if p.y < terrain_h - 0.15 {
                terrain_blocking = true;
                break;
            }
        }
    }

    for (t_ent, std_mat_opt, state_opt) in &mut terrain_cutout_query {
        if let Some(mut state) = state_opt {
            let goal = if terrain_blocking { 1.0_f32 } else { 0.0_f32 };
            state.progress = state.progress + (goal - state.progress) * fade_speed;
            if !terrain_blocking && state.progress <= 0.025 {
                let orig = state.original_handle.clone();
                commands
                    .entity(t_ent)
                    .remove::<MeshMaterial3d<TerrainCutoutMaterial>>()
                    .remove::<CanyonTerrainCutoutState>()
                    .insert(MeshMaterial3d(orig));
            } else if let Some(mut mat) = terrain_cutout_materials.get_mut(&state.cutout_handle) {
                mat.uniforms.camera_pos = Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0);
                mat.uniforms.hero_pos = Vec4::new(hero_focus.x, hero_focus.y, hero_focus.z, 1.0);
                mat.uniforms.edge_color = edge_color;
                mat.uniforms.params = Vec4::new(
                    state.progress,
                    config.camera.occlusion_terrain_cutout_radius,
                    now_secs,
                    config.camera.occlusion_terrain_rim_width,
                );
            }
        } else if terrain_blocking {
            if let Some(std_comp) = std_mat_opt {
                let orig_handle = std_comp.0.clone();
                let init_progress = fade_speed;
                let cutout_handle = terrain_cutout_materials.add(TerrainCutoutMaterial {
                    uniforms: TerrainCutoutUniforms {
                        camera_pos: Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, 1.0),
                        hero_pos: Vec4::new(hero_focus.x, hero_focus.y, hero_focus.z, 1.0),
                        edge_color,
                        params: Vec4::new(
                            init_progress,
                            config.camera.occlusion_terrain_cutout_radius,
                            now_secs,
                            config.camera.occlusion_terrain_rim_width,
                        ),
                    },
                });
                commands
                    .entity(t_ent)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert((
                        MeshMaterial3d(cutout_handle.clone()),
                        CanyonTerrainCutoutState {
                            original_handle: orig_handle,
                            cutout_handle,
                            progress: init_progress,
                        },
                    ));
            }
        }
    }
}


// -----------------------------------------------------------------------------
// سیستم‌های شیدر آب (WESL)، مه آبشار و انیمیشن آبشارهای درون فایل GLB
// -----------------------------------------------------------------------------

fn bake_water_foam_noise_texture() -> Image {
    let size = 256_usize;
    let mut data = vec![0u8; size * size * 4];

    for y in 0..size {
        for x in 0..size {
            let u = (x as f32) / (size as f32);
            let v = (y as f32) / (size as f32);
            let a = u * std::f32::consts::TAU;
            let b = v * std::f32::consts::TAU;

            let w1 = (a.sin() * b.cos() + (a * 2.0 + 1.1).cos() * (b * 2.0 - 0.7).sin()) * 0.25 + 0.5;
            let w2 = ((a * 3.0 - b * 2.0).sin() * (b * 3.0 + a).cos()) * 0.5 + 0.5;
            let w3 = ((a * 5.0 + b * 4.0).sin() * 0.5 + 0.5).powi(2);

            let r = (w1 * 0.65 + w3 * 0.35).clamp(0.0, 1.0);
            let g = (w2 * 0.65 + w3 * 0.35).clamp(0.0, 1.0);
            let bl = ((r + g) * 0.5).clamp(0.0, 1.0);

            let idx = (y * size + x) * 4;
            data[idx] = (r * 255.0) as u8;
            data[idx + 1] = (g * 255.0) as u8;
            data[idx + 2] = (bl * 255.0) as u8;
            data[idx + 3] = 255;
        }
    }

    let mut img = Image::new(
        Extent3d {
            width: size as u32,
            height: size as u32,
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

fn water_shader_update_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    top_bar: Res<LatestTopBarState>,
    prediction: Res<ClientPhysicsPredictionState>,
    camera_query: Query<&GlobalTransform, With<MobaCamera>>,
    mut water_materials: ResMut<Assets<WaterSurfaceMaterial>>,
    mut prev_hero_pos: Local<Option<Vec3>>,
    mut rain_fade: Local<f32>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs().max(0.0001);
    let cam_pos = camera_query
        .single()
        .map(|gtf| gtf.translation())
        .unwrap_or(Vec3::new(0.0, 23.0, 17.5));

    let hero_ripple = if let Some(hero_pos) = prediction.latest_authoritative_feet_pos {
        let speed = if let Some(prev) = *prev_hero_pos {
            (hero_pos - prev).xz().length() / dt
        } else {
            0.0
        };
        *prev_hero_pos = Some(hero_pos);
        let in_water = moba_shared::sample_water_surface_at(&config, hero_pos).is_some();
        Vec4::new(
            hero_pos.x,
            hero_pos.y,
            hero_pos.z,
            if in_water { speed } else { -1.0 },
        )
    } else {
        Vec4::new(0.0, 0.0, 0.0, -1.0)
    };

    let target_rain = if top_bar.current_weather == Some(WeatherKind::Rainy) { 1.0 } else { 0.0 };
    let r_step = dt / config.weather.transition_duration_secs.max(0.1);
    if *rain_fade < target_rain {
        *rain_fade = (*rain_fade + r_step).min(target_rain);
    } else {
        *rain_fade = (*rain_fade - r_step).max(target_rain);
    }

    for (_, mat) in water_materials.iter_mut() {
        mat.uniforms.flow_and_params.z = t;
        mat.uniforms.foam_color.w = *rain_fade;
        mat.uniforms.camera_pos.x = cam_pos.x;
        mat.uniforms.camera_pos.y = cam_pos.y;
        mat.uniforms.camera_pos.z = cam_pos.z;
        mat.uniforms.player_ripple = hero_ripple;
    }
}

fn waterfall_mist_particle_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    mut render_state: ResMut<ClientRenderState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut water_materials: ResMut<Assets<WaterSurfaceMaterial>>,
    mut images: ResMut<Assets<Image>>,
    camera_query: Query<&GlobalTransform, With<MobaCamera>>,
    mut emitter_query: Query<&mut WaterfallMistEmitter>,
    mut mist_query: Query<(Entity, &mut Transform, &mut WaterfallMistParticle)>,
    mut cached_assets: Local<Option<(Handle<Mesh>, Handle<WaterSurfaceMaterial>)>>,
) {
    let (mist_mesh, mist_mat) = cached_assets.get_or_insert_with(|| {
        let m = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
        let noise_tex = images.add(bake_water_foam_noise_texture());
        let mat = water_materials.add(WaterSurfaceMaterial {
            uniforms: WaterUniforms {
                base_color: Vec4::new(0.85, 0.96, 1.0, 0.42),
                foam_color: Vec4::new(0.88, 0.97, 1.0, 1.0),
                flow_and_params: Vec4::new(0.0, 0.0, 0.0, 2.0),
                camera_pos: Vec4::new(0.0, 23.0, 17.5, 0.2),
                player_ripple: Vec4::new(0.0, 0.0, 0.0, -1.0),
            },
            foam_tex: noise_tex,
        });
        (m, mat)
    });

    let dt = time.delta_secs();
    let cam_pos = camera_query
        .single()
        .map(|gtf| gtf.translation())
        .unwrap_or(Vec3::new(0.0, 23.0, 17.5));

    let mist_cull_sq =
        config.performance.waterfall_mist_cull_distance * config.performance.waterfall_mist_cull_distance;
    let mut active_mist_count = mist_query.iter().count();
    let max_active_mist = config.performance.waterfall_mist_max_active;

    for mut emitter in &mut emitter_query {
        if emitter.base_pos.distance_squared(cam_pos) > mist_cull_sq {
            continue;
        }
        emitter.timer.tick(time.delta());
        if emitter.timer.just_finished() && active_mist_count < max_active_mist {
            let puff_count = if emitter.width > 20.0 { 7 } else { 3 };
            for _ in 0..puff_count {
                if active_mist_count >= max_active_mist {
                    break;
                }
                active_mist_count += 1;
                let rx = render_state.next_fx_rand() - 0.5;
                let rz = render_state.next_fx_rand() - 0.5;
                let ry = render_state.next_fx_rand();
                let spawn_p = emitter.base_pos + Vec3::new(rx * emitter.width * 0.85, 0.25 + ry * 0.5, rz * 3.2);
                let vel = Vec3::new(rx * 4.2, 1.4 + ry * 1.8, rz * 4.2);
                commands.spawn((
                    Mesh3d(mist_mesh.clone()),
                    MeshMaterial3d(mist_mat.clone()),
                    Transform::from_translation(spawn_p)
                        .looking_at(cam_pos, Vec3::Y)
                        .with_scale(Vec3::splat(1.8)),
                    WaterfallMistParticle {
                        vel,
                        timer: Timer::from_seconds(1.15, TimerMode::Once),
                        start_scale: 1.8,
                        end_scale: 5.6,
                    },
                    NotShadowCaster,
                ));
            }
        }
    }

    for (entity, mut tf, mut p) in &mut mist_query {
        p.timer.tick(time.delta());
        tf.translation += p.vel * dt;
        p.vel *= (1.0 - 1.15 * dt).max(0.08);
        let frac = p.timer.fraction();
        let fade = (1.0 - (frac - 0.55).max(0.0) / 0.45).clamp(0.0, 1.0);
        let s = p.start_scale.lerp(p.end_scale, frac) * fade.max(0.05);
        tf.look_at(cam_pos, Vec3::Y);
        tf.rotate_local_x(std::f32::consts::FRAC_PI_2);
        tf.scale = Vec3::splat(s);
        if p.timer.is_finished() {
            safe_despawn(&mut commands, entity);
        }
    }
}

fn ensure_repeat_sampler(img: &mut Image) {
    let desc = match &mut img.sampler {
        ImageSampler::Descriptor(d) => d,
        ImageSampler::Default => {
            img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
            match &mut img.sampler {
                ImageSampler::Descriptor(d) => d,
                _ => return,
            }
        }
    };
    desc.address_mode_u = ImageAddressMode::Repeat;
    desc.address_mode_v = ImageAddressMode::Repeat;
}

#[derive(Component)]
struct GlbWaterChecked;

/// انیمیت خودکار آبشارها و آب‌های عمیق درون مدل‌های `.glb` با حفظ کامل متریال و تکسچر اصلی مدل
fn animate_glb_waterfall_materials_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    camera_query: Query<&GlobalTransform, With<MobaCamera>>,
    mut candidate_query: Query<
        (Entity, &mut MeshMaterial3d<StandardMaterial>, Option<&Name>, Option<&GltfMaterialName>),
        (Without<GlbAnimatedWaterTag>, Without<GlbWaterChecked>),
    >,
    tagged_query: Query<(&MeshMaterial3d<StandardMaterial>, &GlbAnimatedWaterTag, &GlobalTransform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (ent, mut mat_comp, name_opt, gltf_mat_opt) in &mut candidate_query {

        let name_str = name_opt.map(|n| n.as_str().to_lowercase()).unwrap_or_default();
        let mat_str = gltf_mat_opt.map(|m| m.0.to_lowercase()).unwrap_or_default();

        let is_waterfall = name_str.contains("waterfall")
            || name_str.contains("cascade")
            || name_str.contains("abshar")
            || mat_str.contains("waterfall")
            || mat_str.contains("cascade")
            || mat_str.contains("abshar");

        let is_deep_water = !is_waterfall
            && (name_str.contains("water")
                || name_str.contains("river")
                || name_str.contains("pond")
                || name_str.contains("pool")
                || name_str.contains("lake")
                || mat_str.contains("water")
                || mat_str.contains("river")
                || mat_str.contains("pond")
                || mat_str.contains("pool")
                || mat_str.contains("lake"));

        if is_waterfall || is_deep_water {
            if let Some(cloned_mat) = materials.get(&mat_comp.0).cloned() {
                mat_comp.0 = materials.add(cloned_mat);
            }
            if let Some(mat) = materials.get(&mat_comp.0) {
                if let Some(ref tex_h) = mat.base_color_texture {
                    if let Some(mut img) = images.get_mut(tex_h) {
                        ensure_repeat_sampler(&mut img);
                    }
                }
                if let Some(ref norm_h) = mat.normal_map_texture {
                    if let Some(mut img) = images.get_mut(norm_h) {
                        ensure_repeat_sampler(&mut img);
                    }
                }
            }
            commands
                .entity(ent)
                .insert(GlbAnimatedWaterTag { is_waterfall });
        } else {
            commands.entity(ent).insert(GlbWaterChecked);
        }
    }

    let t = time.elapsed_secs();
    let cam_pos = camera_query.single().ok().map(|gtf| gtf.translation());
    let cull_sq =
        config.performance.glb_water_anim_cull_distance * config.performance.glb_water_anim_cull_distance;
    for (mat_comp, tag, gtf) in &tagged_query {
        if let Some(cp) = cam_pos {
            if gtf.translation().distance_squared(cp) > cull_sq {
                continue;
            }
        }
        if let Some(mut mat) = materials.get_mut(&mat_comp.0) {
            if tag.is_waterfall {
                let offset_y = -(t * 1.25).fract();
                mat.uv_transform = Affine2::from_translation(Vec2::new(0.0, offset_y));
            } else {
                let offset_x = (t * 0.14).fract();
                let offset_y = (t * 0.10).fract();
                mat.uv_transform = Affine2::from_translation(Vec2::new(offset_x, offset_y));
            }
        }
    }
}


// -----------------------------------------------------------------------------
// رابط کاربری نمایش تمام پارامترهای هیرو و اسلحه (Server-Authoritative HUD)
// -----------------------------------------------------------------------------

const XP_RING_SEGMENTS: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeroStatKind {
    Dmg,
    Rate,
    Range,
    Armor,
    Speed,
    Vision,
    Ammo,
    Grenade,
}

#[derive(Component)]
struct HeroStatBonusText(HeroStatKind);

fn spawn_stat_chip(
    row: &mut ChildSpawnerCommands,
    icon_label: &str,
    icon_color: Color,
    marker: impl Component,
    kind: HeroStatKind,
) {
    row.spawn((
        Node {
            padding: UiRect::axes(px(7.0), px(4.0)),
            column_gap: px(4.0),
            align_items: AlignItems::Center,
            border: UiRect::all(px(1.0)),
            border_radius: BorderRadius::all(px(5.0)),
            ..default()
        },
        BorderColor::all(Color::srgba(0.28, 0.34, 0.42, 0.55)),
        BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.85)),
    ))
    .with_children(|chip| {
        chip.spawn((
            Node {
                width: px(16.0),
                height: px(16.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(icon_color),
        ))
        .with_children(|ic| {
            ic.spawn((
                Text::new(icon_label),
                TextFont {
                    font_size: FontSize::Px(9.5),
                    ..default()
                },
                TextColor(Color::srgb(0.05, 0.06, 0.08)),
            ));
        });

        chip.spawn((
            marker,
            Text::new("--"),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::srgb(0.92, 0.95, 0.99)),
        ));

        chip.spawn((
            HeroStatBonusText(kind),
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::srgb(0.28, 0.95, 0.52)),
        ));
    });
}

#[derive(Component)]
struct HeroHudRoot;

fn spawn_hero_hud_ui(commands: &mut Commands) {
    commands
        .spawn((
            HeroHudRoot,
            RelativeCursorPosition::default(),
            Node {
                position_type: PositionType::Absolute,
                left: px(16.0),
                bottom: px(16.0),
                padding: UiRect::all(px(12.0)),
                flex_direction: FlexDirection::Row,
                column_gap: px(14.0),
                align_items: AlignItems::Center,
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(10.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.42, 0.58, 0.72, 0.78)),
            BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.90)),
        ))
        .with_children(|root| {
            // ستون چپ فشرده: تصویر هیرو بالا + دایره سطح و حلقه XP دقیقاً زیر آن (بدون تداخل با اینونتوری)
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(5.0),
                    width: px(68.0),
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .with_children(|lvl_col| {
                // تصویر پرتره هیرو در بالا
                lvl_col
                    .spawn((
                        HeroHudPortraitFrame,
                        Node {
                            width: px(62.0),
                            height: px(62.0),
                            flex_shrink: 0.0,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::all(px(2.0)),
                            border_radius: BorderRadius::all(px(8.0)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        BorderColor::all(Color::srgb(0.95, 0.78, 0.24)),
                        BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.96)),
                    ))
                    .with_children(|pf| {
                        pf.spawn((
                            HeroHudPortraitImage,
                            ImageNode::default(),
                            Node {
                                width: percent(100),
                                height: percent(100),
                                border_radius: BorderRadius::all(px(6.0)),
                                ..default()
                            },
                        ));
                    });

                // دایره سطح + حلقه XP فشرده زیر عکس هیرو
                let ring_box = 48.0_f32;
                let center_xy = ring_box * 0.5;
                let arc_r = 21.0_f32;
                let seg_size = 4.2_f32;

                lvl_col
                    .spawn(Node {
                        width: px(ring_box),
                        height: px(ring_box),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|ring| {
                        for i in 0..XP_RING_SEGMENTS {
                            let angle = -std::f32::consts::FRAC_PI_2
                                + (i as f32) * (std::f32::consts::TAU / XP_RING_SEGMENTS as f32);
                            let sx = center_xy + angle.cos() * arc_r - seg_size * 0.5;
                            let sy = center_xy + angle.sin() * arc_r - seg_size * 0.5;
                            ring.spawn((
                                HeroHudXpSegment { index: i },
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: px(sx),
                                    top: px(sy),
                                    width: px(seg_size),
                                    height: px(seg_size),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.20, 0.24, 0.30, 0.65)),
                            ));
                        }

                        ring.spawn((
                            Node {
                                width: px(32.0),
                                height: px(32.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(px(2.0)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BorderColor::all(Color::srgb(0.95, 0.78, 0.24)),
                            BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.92)),
                        ))
                        .with_children(|inner| {
                            inner.spawn((
                                HeroHudLevelText,
                                Text::new("1"),
                                TextFont {
                                    font_size: FontSize::Px(14.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.88, 0.36)),
                            ));
                        });
                    });

                lvl_col.spawn((
                    HeroHudXpLabelText,
                    Text::new("0/240"),
                    TextFont {
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.78, 0.45)),
                ));
            });

            // ستون راست فشرده: نام هیرو، گلد، نوار سلامتی و کارت‌های آمار
            root.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(6.0),
                width: px(386.0),
                ..default()
            })
            .with_children(|info| {
                // ردیف ۱: نام هیرو + سکه گلد + آمار KDA/LH/DN
                info.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|top| {
                    top.spawn((
                        HeroHudHeaderText,
                        Text::new("Hero"),
                        TextFont {
                            font_size: FontSize::Px(14.5),
                            ..default()
                        },
                        TextColor(Color::srgb(0.96, 0.98, 1.0)),
                    ));

                    top.spawn((
                        Node {
                            padding: UiRect::axes(px(8.0), px(3.0)),
                            column_gap: px(5.0),
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(px(5.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.28, 0.22, 0.06, 0.85)),
                    ))
                    .with_children(|g| {
                        g.spawn((
                            Node {
                                width: px(11.0),
                                height: px(11.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(Color::srgb(1.0, 0.82, 0.16)),
                        ));
                        g.spawn((
                            HeroHudGoldText,
                            Text::new("600"),
                            TextFont {
                                font_size: FontSize::Px(12.5),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.88, 0.35)),
                        ));
                    });
                });

                // ردیف ۲: نوار سلامتی (HP) با متن دقیق داخل نوار
                info.spawn((
                    Node {
                        width: percent(100),
                        height: px(18.0),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(4.0)),
                        overflow: Overflow::clip(),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.22, 0.28, 0.35, 0.9)),
                    BackgroundColor(Color::srgb(0.10, 0.12, 0.15)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        HeroHpBarFill,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0.0),
                            top: px(0.0),
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.16, 0.78, 0.38)),
                    ));
                    bar.spawn((
                        HeroHpBarText,
                        Text::new("650 / 650 (+2.5/s)"),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

                // ردیف ۲-ب: نوار آبی Stamina زیر نوار سلامتی
                info.spawn((
                    Node {
                        width: percent(100),
                        height: px(14.0),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(4.0)),
                        overflow: Overflow::clip(),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.18, 0.34, 0.52, 0.9)),
                    BackgroundColor(Color::srgb(0.07, 0.10, 0.16)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        HeroStaminaBarFill,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0.0),
                            top: px(0.0),
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.14, 0.58, 0.96)),
                    ));
                    bar.spawn((
                        HeroStaminaBarText,
                        Text::new("STAMINA 100 / 100 (+15.0/s)"),
                        TextFont {
                            font_size: FontSize::Px(9.5),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

                // ردیف ۳: مهمات و نارنجک (آمار KDA/LH/DN به بالا سمت چپ منتقل شد)
                info.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::FlexEnd,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|mid| {

                    mid.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: px(6.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|chips| {
                        spawn_stat_chip(chips, "A", Color::srgb(0.98, 0.80, 0.22), HeroStatAmmoText, HeroStatKind::Ammo);
                        spawn_stat_chip(chips, "G", Color::srgb(1.0, 0.45, 0.14), HeroStatGrenadeText, HeroStatKind::Grenade);
                    });
                });

                // ردیف ۴: ۶ کارت آمار با آیکون رنگی مفهومی + نمایش +-number باف/دیباف آیتم‌ها
                info.spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(6.0),
                    row_gap: px(6.0),
                    ..default()
                })
                .with_children(|grid| {
                    spawn_stat_chip(grid, "D", Color::srgb(0.95, 0.30, 0.28), HeroStatDmgText, HeroStatKind::Dmg);
                    spawn_stat_chip(grid, "F", Color::srgb(0.98, 0.58, 0.18), HeroStatRateText, HeroStatKind::Rate);
                    spawn_stat_chip(grid, "R", Color::srgb(0.24, 0.86, 0.94), HeroStatRangeText, HeroStatKind::Range);
                    spawn_stat_chip(grid, "S", Color::srgb(0.36, 0.64, 0.98), HeroStatArmorText, HeroStatKind::Armor);
                    spawn_stat_chip(grid, "M", Color::srgb(0.26, 0.88, 0.52), HeroStatSpeedText, HeroStatKind::Speed);
                    spawn_stat_chip(grid, "V", Color::srgb(0.76, 0.48, 0.98), HeroStatVisionText, HeroStatKind::Vision);
                });
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
#[derive(Component)]
struct HeroHudPortraitFrame;

#[derive(Component)]
struct HeroHudPortraitImage;

#[derive(SystemParam)]
struct HeroHudExtraStatQueries<'w, 's> {
    asset_server: Res<'w, AssetServer>,
    portrait_frame_q: Query<'w, 's, (&'static mut Node, &'static mut BorderColor), (With<HeroHudPortraitFrame>, Without<HeroHpBarFill>)>,
    portrait_img_q: Query<'w, 's, &'static mut ImageNode, With<HeroHudPortraitImage>>,

    dmg_q: Query<'w, 's, &'static mut Text, (With<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    rate_q: Query<'w, 's, &'static mut Text, (With<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    range_q: Query<'w, 's, &'static mut Text, (With<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    armor_q: Query<'w, 's, &'static mut Text, (With<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    speed_q: Query<'w, 's, &'static mut Text, (With<HeroStatSpeedText>, Without<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    vision_q: Query<'w, 's, &'static mut Text, (With<HeroStatVisionText>, Without<HeroStatSpeedText>, Without<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    ammo_q: Query<'w, 's, &'static mut Text, (With<HeroStatAmmoText>, Without<HeroStatGrenadeText>, Without<HeroStatVisionText>, Without<HeroStatSpeedText>, Without<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    grenade_q: Query<'w, 's, &'static mut Text, (With<HeroStatGrenadeText>, Without<HeroStatAmmoText>, Without<HeroStatVisionText>, Without<HeroStatSpeedText>, Without<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    bonus_q: Query<'w, 's, (&'static HeroStatBonusText, &'static mut Text, &'static mut TextColor), (Without<HeroStatGrenadeText>, Without<HeroStatAmmoText>, Without<HeroStatVisionText>, Without<HeroStatSpeedText>, Without<HeroStatArmorText>, Without<HeroStatRangeText>, Without<HeroStatRateText>, Without<HeroStatDmgText>, Without<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
}

fn update_hero_hud_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    items_cfg: Res<ItemsConfig>,
    top_bar: Res<LatestTopBarState>,
    hero_state: Res<LatestHeroSnapshot>,
    inspect_p: HudInspectParams,
    mut extra_stats: HeroHudExtraStatQueries,
    mut hp_bar_query: Query<(&mut Node, &mut BackgroundColor), With<HeroHpBarFill>>,
    mut xp_seg_query: Query<(&HeroHudXpSegment, &mut BackgroundColor), Without<HeroHpBarFill>>,
    mut header_q: Query<&mut Text, With<HeroHudHeaderText>>,
    mut gold_q: Query<&mut Text, (With<HeroHudGoldText>, Without<HeroHudHeaderText>)>,
    mut kda_q: Query<&mut Text, (With<HeroHudKdaText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>)>,
    mut lvl_q: Query<&mut Text, (With<HeroHudLevelText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>)>,
    mut xp_lbl_q: Query<&mut Text, (With<HeroHudXpLabelText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>)>,
    mut hp_txt_q: Query<&mut Text, (With<HeroHpBarText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>, Without<HeroHudXpLabelText>)>,
    mut hud_cache: Local<(f32, bool, String)>,
) {
    let (refresh_accum, initialized, last_portrait_hero_id) = &mut *hud_cache;
    let any_changed = !*initialized
        || hero_state.is_changed()
        || inspect_p.inspected.is_changed()
        || inspect_p.courier_ctrl.is_changed();
    *refresh_accum += time.delta_secs();
    if !any_changed && *refresh_accum < config.performance.hud_refresh_interval_secs {
        return;
    }
    *initialized = true;
    *refresh_accum = 0.0;

    let h = &hero_state.0;
    let clear_bonuses = |extra: &mut HeroHudExtraStatQueries| {
        for (_, mut bt, _) in &mut extra.bonus_q {
            if !bt.is_empty() {
                bt.clear();
            }
        }
    };
    let set_unit_extra_stats = |extra: &mut HeroHudExtraStatQueries,
                                lvl_q: &mut Query<&mut Text, (With<HeroHudLevelText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>)>,
                                xp_q: &mut Query<&mut Text, (With<HeroHudXpLabelText>, Without<HeroHudHeaderText>, Without<HeroHudGoldText>, Without<HeroHudKdaText>, Without<HeroHudLevelText>)>,
                                lvl_str: &str,
                                xp_str: &str,
                                dmg: f32,
                                rate: f32,
                                rng: f32,
                                arm: f32,
                                spd: f32,
                                vis: f32,
                                ammo: &str| {
        if let Ok(mut t) = lvl_q.single_mut() { set_text_if_changed(&mut t, lvl_str); }
        if let Ok(mut t) = xp_q.single_mut() { set_text_if_changed(&mut t, xp_str); }
        if let Ok(mut t) = extra.dmg_q.single_mut() { set_text_if_changed(&mut t, &format!("DMG {:.0}", dmg)); }
        if let Ok(mut t) = extra.rate_q.single_mut() { set_text_if_changed(&mut t, &format!("RATE {:.2}s", rate)); }
        if let Ok(mut t) = extra.range_q.single_mut() { set_text_if_changed(&mut t, &format!("RNG {:.0}m", rng)); }
        if let Ok(mut t) = extra.armor_q.single_mut() { set_text_if_changed(&mut t, &format!("ARM {:.1}", arm)); }
        if let Ok(mut t) = extra.speed_q.single_mut() { set_text_if_changed(&mut t, &format!("SPD {:.1}", spd)); }
        if let Ok(mut t) = extra.vision_q.single_mut() { set_text_if_changed(&mut t, &format!("VIS {:.0}m", vis)); }
        if let Ok(mut t) = extra.ammo_q.single_mut() { set_text_if_changed(&mut t, ammo); }
        if let Ok(mut t) = extra.grenade_q.single_mut() { set_text_if_changed(&mut t, "N/A"); }
    };

    // به‌روزرسانی همیشگی آمار K/D/A و LH/DN خود بازیکن در بالا سمت چپ زیر KEYS و EXIT
    if let Ok(mut t) = kda_q.single_mut() {
        set_text_if_changed(
            &mut t,
            &format!(
                "KDA  {}/{}/{}   |   CS  {}/{}",
                h.kills, h.deaths, h.assists, h.last_hits, h.denies
            ),
        );
    }

    let show_own_courier = inspect_p.courier_ctrl.selected || *inspect_p.inspected == InspectedUnit::OwnCourier;

    // به‌روزرسانی تصویر هیرو در کپسول پایین سمت چپ (هیروی خودی یا هیروی کلیک‌راست‌شده)
    let (portrait_hero_id_opt, portrait_border_col): (Option<&str>, Color) = if show_own_courier {
        (None, Color::srgb(0.28, 0.86, 1.0))
    } else {
        match *inspect_p.inspected {
            InspectedUnit::OwnHero => (Some(h.hero_id.as_str()), Color::srgb(0.95, 0.78, 0.24)),
            InspectedUnit::RemoteHero(slot) => {
                if let Some(rp) = inspect_p.latest_remotes.0.iter().find(|r| r.slot_index == slot) {
                    let b_col = if rp.team == h.team {
                        Color::srgb(0.24, 0.88, 0.56)
                    } else {
                        Color::srgb(0.95, 0.34, 0.34)
                    };
                    (Some(rp.hero_id.as_str()), b_col)
                } else {
                    (Some(h.hero_id.as_str()), Color::srgb(0.95, 0.78, 0.24))
                }
            }
            _ => (None, Color::srgba(0.42, 0.58, 0.72, 0.78)),
        }
    };
    if let Ok((mut pf_node, mut pf_border)) = extra_stats.portrait_frame_q.single_mut() {
        if let Some(target_hid) = portrait_hero_id_opt {
            if let Some(h_def) = config.heroes.iter().find(|hd| hd.id == target_hid) {
                pf_node.display = Display::Flex;
                *pf_border = BorderColor::all(portrait_border_col);
                if last_portrait_hero_id.as_str() != target_hid {
                    *last_portrait_hero_id = target_hid.to_string();
                    if let Ok(mut img_node) = extra_stats.portrait_img_q.single_mut() {
                        img_node.image = extra_stats.asset_server.load(h_def.portrait_path.clone());
                    }
                }
            } else {
                pf_node.display = Display::None;
            }
        } else {
            pf_node.display = Display::None;
        }
    }
    if show_own_courier {
        let my_hero_cfg = config.heroes.iter().find(|hd| hd.id == h.hero_id).unwrap_or(config.active_hero(0));
        let pct = if h.courier_is_dead || h.courier_max_hp <= 0.0 {
            0.0
        } else {
            ((h.courier_hp / h.courier_max_hp) * 100.0).clamp(0.0, 100.0)
        };
        if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
            bar_node.width = percent(pct);
            *bar_col = Color::srgb(0.28, 0.86, 1.0).into();
        }
        if let Ok(mut t) = header_q.single_mut() {
            **t = format!("DRONE COURIER [{:?}]", h.team);
        }
        if let Ok(mut t) = hp_txt_q.single_mut() {
            **t = if h.courier_is_dead {
                format!("DEAD - RESPAWN IN {:.0}s", h.courier_respawn_remaining.ceil())
            } else {
                format!("{:.0} / {:.0} [{:?}]", h.courier_hp, h.courier_max_hp, h.courier_order)
            };
        }

        clear_bonuses(&mut extra_stats);
        set_unit_extra_stats(
            &mut extra_stats,
            &mut lvl_q,
            &mut xp_lbl_q,
            "DRN",
            "FLYING",
            0.0,
            0.0,
            0.0,
            0.0,
            my_hero_cfg.courier.move_speed,
            my_hero_cfg.courier.vision_range,
            "N/A",
        );
        return;
    }

    match *inspect_p.inspected {
        InspectedUnit::EnemyCourier(owner_slot) => {
            if let Some(c) = inspect_p.latest_couriers.0.iter().find(|c| c.owner_slot == owner_slot) {
                let pct = if c.is_dead || c.max_hp <= 0.0 { 0.0 } else { ((c.hp / c.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = Color::srgb(0.95, 0.30, 0.30).into();
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("ENEMY COURIER [{:?}]", c.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() { **t = format!("{:.0} / {:.0}", c.hp, c.max_hp); }

                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(&mut extra_stats, &mut lvl_q, &mut xp_lbl_q, "DRN", "ENEMY", 0.0, 0.0, 0.0, 0.0, 14.0, 6.0, "N/A");
                return;
            }
        }
        InspectedUnit::RemoteHero(slot) => {
            if let Some(rp) = inspect_p.latest_remotes.0.iter().find(|r| r.slot_index == slot) {
                let pct = if rp.is_dead || rp.max_hp <= 0.0 { 0.0 } else { ((rp.hp / rp.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = if rp.team == h.team { Color::srgb(0.16, 0.78, 0.38).into() } else { Color::srgb(0.95, 0.30, 0.30).into() };
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("{} [{:?}]", rp.display_name, rp.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() { **t = format!("{:.0} / {:.0}", rp.hp, rp.max_hp); }

                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(
                    &mut extra_stats,
                    &mut lvl_q,
                    &mut xp_lbl_q,
                    &format!("{}", rp.level),
                    "HERO",
                    rp.weapon_damage,
                    rp.fire_rate_secs,
                    rp.weapon_max_range,
                    rp.armor,
                    rp.move_speed,
                    rp.vision_range,
                    &format!("{}/{}", rp.ammo_in_mag, rp.magazine_size),
                );
                return;
            }
        }
        InspectedUnit::Creep(cid) => {
            if let Some(cr) = inspect_p.latest_creeps.0.iter().find(|c| c.id == cid) {
                let pct = if cr.is_dead || cr.max_hp <= 0.0 { 0.0 } else { ((cr.hp / cr.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = if cr.team == h.team { Color::srgb(0.16, 0.78, 0.38).into() } else { Color::srgb(0.95, 0.30, 0.30).into() };
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("CREEP [{:?}]", cr.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() { **t = format!("{:.0} / {:.0}", cr.hp, cr.max_hp); }
                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(
                    &mut extra_stats,
                    &mut lvl_q,
                    &mut xp_lbl_q,
                    "CRP",
                    "UNIT",
                    cr.damage,
                    cr.fire_rate_secs,
                    cr.attack_range,
                    cr.armor,
                    cr.move_speed,
                    config.creeps.vision_range,
                    "INF",
                );
                return;
            }
        }
        InspectedUnit::Turret(t_idx) => {
            if let (Some(ts), Some(td)) = (inspect_p.latest_turrets.0.get(t_idx), config.map.turrets.get(t_idx)) {
                let pct = if ts.is_dead || ts.max_hp <= 0.0 { 0.0 } else { ((ts.hp / ts.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = if ts.team == h.team { Color::srgb(0.16, 0.78, 0.38).into() } else { Color::srgb(0.95, 0.30, 0.30).into() };
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("TIER {} TURRET [{:?}]", td.tier, ts.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() {
                    **t = if ts.is_invulnerable { format!("{:.0} / {:.0} [INVULNERABLE]", ts.hp, ts.max_hp) } else { format!("{:.0} / {:.0}", ts.hp, ts.max_hp) };
                }
                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(&mut extra_stats, &mut lvl_q, &mut xp_lbl_q, &format!("T{}", td.tier), "TOWER", td.bullet_damage, td.fire_rate_secs, td.attack_range, td.armor, 0.0, td.vision_range, "INF");
                return;
            }
        }
        InspectedUnit::Barracks(b_idx) => {
            if let (Some(bs), Some(bd)) = (inspect_p.latest_barracks.0.get(b_idx), config.map.barracks.get(b_idx)) {
                let pct = if bs.is_dead || bs.max_hp <= 0.0 { 0.0 } else { ((bs.hp / bs.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = if bs.team == h.team { Color::srgb(0.16, 0.78, 0.38).into() } else { Color::srgb(0.95, 0.30, 0.30).into() };
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("{:?} BARRACKS [{:?}]", bd.kind, bs.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() {
                    **t = if bs.is_invulnerable { format!("{:.0} / {:.0} [INVULNERABLE]", bs.hp, bs.max_hp) } else { format!("{:.0} / {:.0}", bs.hp, bs.max_hp) };
                }

                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(&mut extra_stats, &mut lvl_q, &mut xp_lbl_q, "BRK", "BLDG", 0.0, 0.0, 0.0, bd.armor, 0.0, config.map.base_vision_range, "N/A");
                return;
            }
        }
        InspectedUnit::Ancient(a_idx) => {
            if let (Some(ans), Some(ad)) = (inspect_p.latest_ancients.0.get(a_idx), config.map.ancients.get(a_idx)) {
                let pct = if ans.is_dead || ans.max_hp <= 0.0 { 0.0 } else { ((ans.hp / ans.max_hp) * 100.0).clamp(0.0, 100.0) };
                if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
                    bar_node.width = percent(pct);
                    *bar_col = if ans.team == h.team { Color::srgb(0.16, 0.78, 0.38).into() } else { Color::srgb(0.95, 0.30, 0.30).into() };
                }
                if let Ok(mut t) = header_q.single_mut() { **t = format!("ANCIENT CORE [{:?}]", ans.team); }
                if let Ok(mut t) = hp_txt_q.single_mut() {
                    **t = if ans.is_invulnerable { format!("{:.0} / {:.0} [INVULNERABLE]", ans.hp, ans.max_hp) } else { format!("{:.0} / {:.0}", ans.hp, ans.max_hp) };
                }

                clear_bonuses(&mut extra_stats);
                set_unit_extra_stats(&mut extra_stats, &mut lvl_q, &mut xp_lbl_q, "ANC", "CORE", 0.0, 0.0, 0.0, ad.armor, 0.0, config.map.base_vision_range, "N/A");
                return;
            }
        }
        InspectedUnit::OwnHero | InspectedUnit::OwnCourier => {}
    }

    let hp_pct = ((h.hp / h.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0);

    if let Ok((mut bar_node, mut bar_col)) = hp_bar_query.single_mut() {
        bar_node.width = percent(hp_pct);
        *bar_col = if hp_pct > 50.0 {
            Color::srgb(0.16, 0.78, 0.38).into()
        } else if hp_pct > 25.0 {
            Color::srgb(0.88, 0.65, 0.15).into()
        } else {
            Color::srgb(0.88, 0.20, 0.20).into()
        };
    }

    let xp_frac = if h.level >= 25 || h.xp_for_next_level == 0 {
        1.0
    } else {
        (h.xp_into_level as f32 / h.xp_for_next_level as f32).clamp(0.0, 1.0)
    };
    let lit_count = (xp_frac * XP_RING_SEGMENTS as f32).round() as usize;
    let lit_col = Color::srgb(1.0, 0.84, 0.24);
    let dim_col = Color::srgba(0.20, 0.24, 0.30, 0.65);
    for (seg, mut bg) in &mut xp_seg_query {
        *bg = if seg.index < lit_count {
            lit_col.into()
        } else {
            dim_col.into()
        };
    }

    if let Ok(mut t) = header_q.single_mut() {
        **t = format!("{} [{:?}]", h.display_name, h.team);
    }
    if let Ok(mut t) = gold_q.single_mut() {
        **t = format!("{}", h.gold);
    }

    if let Ok(mut t) = lvl_q.single_mut() {
        **t = format!("{}", h.level);
    }
    if let Ok(mut t) = xp_lbl_q.single_mut() {
        **t = if h.level >= 25 {
            "MAX LVL".to_string()
        } else {
            format!("{}/{}", h.xp_into_level, h.xp_for_next_level)
        };
    }
    if let Ok(mut t) = hp_txt_q.single_mut() {
        if h.respawn_remaining > 0.0 {
            **t = format!("DEAD - RESPAWN IN {}s", h.respawn_remaining.ceil() as u32);
        } else if h.in_fountain {
            **t = format!("{:.0} / {:.0} (+{:.1}/s) [FOUNTAIN]", h.hp, h.max_hp, h.hp_regen_per_sec);
        } else {
            **t = format!("{:.0} / {:.0} (+{:.1}/s)", h.hp, h.max_hp, h.hp_regen_per_sec);
        }
    }
    let hero_def = config
        .heroes
        .iter()
        .find(|hd| hd.id == h.hero_id)
        .unwrap_or_else(|| config.active_hero(0));
    let mut mods = items_cfg.sum_inventory_modifiers(&h.inventory);
    let cur_weather = top_bar.current_weather.unwrap_or(config.weather.initial_weather);
    let is_night = config.is_night_at(top_bar.match_elapsed_secs);
    let env_mod = hero_def
        .environment
        .combined(is_night, cur_weather)
        .to_item_stats_modifier();
    mods.add(&env_mod);

    let levels_gained = h.level.saturating_sub(1) as f32;
    let growth = &hero_def.level_growth;
    let is_pistol = h.active_weapon == ActiveWeaponSlot::Pistol;
    let base_dmg = if is_pistol {
        hero_def.pistol.damage + growth.pistol_damage_per_level * levels_gained
    } else if hero_def.weapon.weapon_kind == WeaponKind::ElectricBeam
        || hero_def.weapon.weapon_kind == WeaponKind::FlameBeam
    {
        hero_def.weapon.beam_dps + growth.beam_dps_per_level * levels_gained
    } else {
        hero_def.weapon.damage + growth.damage_per_level * levels_gained
    };
    let base_rate = if is_pistol {
        (hero_def.pistol.fire_rate_secs - growth.pistol_fire_rate_reduction_per_level * levels_gained)
            .max(config.combat.min_fire_rate_secs)
    } else {
        (hero_def.weapon.fire_rate_secs - growth.fire_rate_reduction_per_level * levels_gained)
            .max(config.combat.min_fire_rate_secs)
    };
    let base_rng = if is_pistol {
        hero_def.pistol.max_range
    } else {
        hero_def.weapon.max_range + growth.max_range_per_level * levels_gained
    };
    let base_arm = hero_def.armor + growth.armor_per_level * levels_gained;
    let base_spd = config.soldier.run_speed * hero_def.move_speed_multiplier;
    let base_vis = hero_def.vision_range;
    let item_mag = if is_pistol { mods.pistol_magazine_bonus } else { mods.primary_magazine_bonus };
    let base_mag = ((h.magazine_size as i32) - item_mag).max(1);

    // اختلاف زنده و کامل تمام تغییرات (آیتم‌ها + شب/آب‌وهوا + باف‌ها و دیباف‌های پیستول، سلاح اصلی و نارنجک‌ها)
    let delta_dmg = h.weapon_damage - base_dmg;
    let delta_rate_pct = if h.fire_rate_secs > 1e-4 && base_rate > 1e-4 {
        ((base_rate / h.fire_rate_secs) - 1.0) * 100.0
    } else {
        0.0
    };
    let delta_rng = h.weapon_max_range - base_rng;
    let delta_arm = h.armor - base_arm;
    let delta_spd = h.move_speed - base_spd;
    let delta_vis = h.vision_range - base_vis;

    if let Ok(mut t) = extra_stats.dmg_q.single_mut() {
        **t = format!("DMG {:.0}", base_dmg);
    }
    if let Ok(mut t) = extra_stats.rate_q.single_mut() {
        **t = format!("Rate {:.2}s | Rld {:.2}s", h.fire_rate_secs, h.reload_duration_secs);
    }
    if let Ok(mut t) = extra_stats.range_q.single_mut() {
        **t = format!("Rng {:.0}m", base_rng);
    }
    if let Ok(mut t) = extra_stats.armor_q.single_mut() {
        **t = format!("Arm {:.1}", base_arm);
    }
    if let Ok(mut t) = extra_stats.speed_q.single_mut() {
        **t = format!("Spd {:.1}", base_spd);
    }
    if let Ok(mut t) = extra_stats.vision_q.single_mut() {
        **t = format!("Vis {:.0}m", base_vis);
    }
    if let Ok(mut t) = extra_stats.ammo_q.single_mut() {
        let tag = if is_pistol { "PISTOL" } else { "RIFLE" };
        **t = format!("[E] {} {}/{}", tag, h.ammo_in_mag, base_mag);
    }
    if let Ok(mut t) = extra_stats.grenade_q.single_mut() {
        let g_tag = h.grenade_kind.short_label();
        if h.grenade_charges < h.grenade_max_charges && h.grenade_recharge_remaining > 0.0 {
            **t = format!(
                "[F] {} {}/{} ({}s)",
                g_tag,
                h.grenade_charges,
                h.grenade_max_charges,
                h.grenade_recharge_remaining.ceil() as u32
            );
        } else {
            **t = format!("[F] {} {}/{}", g_tag, h.grenade_charges, h.grenade_max_charges);
        }
    }

    let green = Color::srgb(0.26, 0.96, 0.50);
    let red = Color::srgb(0.98, 0.34, 0.34);
    for (bkind, mut bt, mut bc) in &mut extra_stats.bonus_q {
        match bkind.0 {
            HeroStatKind::Dmg => {
                if delta_dmg > 0.4 {
                    **bt = format!("+{:.0}", delta_dmg);
                    *bc = TextColor(green);
                } else if delta_dmg < -0.4 {
                    **bt = format!("{:.0}", delta_dmg);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Rate => {
                if delta_rate_pct > 0.5 {
                    **bt = format!("+{:.0}%", delta_rate_pct);
                    *bc = TextColor(green);
                } else if delta_rate_pct < -0.5 {
                    **bt = format!("{:.0}%", delta_rate_pct);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Range => {
                if delta_rng > 0.05 {
                    **bt = format!("+{:.0}m", delta_rng);
                    *bc = TextColor(green);
                } else if delta_rng < -0.05 {
                    **bt = format!("{:.0}m", delta_rng);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Armor => {
                if delta_arm > 0.05 {
                    **bt = format!("+{:.1}", delta_arm);
                    *bc = TextColor(green);
                } else if delta_arm < -0.05 {
                    **bt = format!("{:.1}", delta_arm);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Speed => {
                if delta_spd > 0.05 {
                    **bt = format!("+{:.1}", delta_spd);
                    *bc = TextColor(green);
                } else if delta_spd < -0.05 {
                    **bt = format!("{:.1}", delta_spd);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Vision => {
                if delta_vis > 0.25 {
                    **bt = format!("+{:.0}m", delta_vis);
                    *bc = TextColor(green);
                } else if delta_vis < -0.25 {
                    **bt = format!("{:.0}m", delta_vis);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Ammo => {
                if item_mag > 0 {
                    **bt = format!("+{}", item_mag);
                    *bc = TextColor(green);
                } else if item_mag < 0 {
                    **bt = format!("{}", item_mag);
                    *bc = TextColor(red);
                } else {
                    bt.clear();
                }
            }
            HeroStatKind::Grenade => {
                bt.clear();
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn boss_roar_shockwave_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut pending: ResMut<PendingBossRoarQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut wave_q: Query<
        (Entity, &mut Transform, &mut BossRoarShockwaveVfx),
        Without<BossRoarDustPuff>,
    >,
    mut dust_q: Query<
        (Entity, &mut Transform, &mut BossRoarDustPuff),
        Without<BossRoarShockwaveVfx>,
    >,
) {
    for ev in pending.0.drain(..) {
        let dur = ev.shockwave_duration_secs.max(0.1);
        let c = ev.air_wave_color_rgb;

        // ۱. موج فشرده‌سازی هوا (تقریباً نامرئی و شیشه‌ای-بادی، بدون رنگ نارنجی)
        let ring_mesh = meshes.add(Torus::new(0.92, 1.0));
        let dome_mesh = meshes.add(Sphere::new(1.0));

        for (scale_mult, alpha_mult, y_off) in [(1.0_f32, 1.0_f32, 0.25_f32), (0.76_f32, 0.65_f32, 0.85_f32)] {
            let base_alpha = (ev.air_wave_alpha * alpha_mult).clamp(0.02, 0.45);
            let ring_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(c.0, c.1, c.2, base_alpha),
                emissive: LinearRgba::new(c.0 * 0.35, c.1 * 0.38, c.2 * 0.45, 1.0),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.08,
                reflectance: 0.9,
                unlit: true,
                ..default()
            });
            commands.spawn((
                BossRoarShockwaveVfx {
                    timer: Timer::from_seconds(dur, TimerMode::Once),
                    max_radius: ev.shockwave_radius * scale_mult,
                    is_dome: false,
                    base_alpha,
                    mat_handle: ring_mat.clone(),
                },
                Mesh3d(ring_mesh.clone()),
                MeshMaterial3d(ring_mat),
                Transform::from_xyz(ev.pos.x, ev.ground_y + y_off, ev.pos.z)
                    .with_scale(Vec3::new(0.6, 0.45, 0.6)),
                NotShadowCaster,
            ));
        }

        let dome_alpha = (ev.air_wave_alpha * 0.42).clamp(0.015, 0.20);
        let dome_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(c.0, c.1, c.2, dome_alpha),
            emissive: LinearRgba::new(c.0 * 0.20, c.1 * 0.24, c.2 * 0.30, 1.0),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            BossRoarShockwaveVfx {
                timer: Timer::from_seconds(dur * 0.9, TimerMode::Once),
                max_radius: ev.shockwave_radius * 0.88,
                is_dome: true,
                base_alpha: dome_alpha,
                mat_handle: dome_mat.clone(),
            },
            Mesh3d(dome_mesh),
            MeshMaterial3d(dome_mat),
            Transform::from_xyz(ev.pos.x, ev.ground_y + 0.35, ev.pos.z).with_scale(Vec3::splat(0.5)),
            NotShadowCaster,
        ));

        // ۲. گرد و خاک غلیظ که از روی کف غار به تمام اطراف پرتاب می‌شود و بالا می‌رود
        let dust_mesh = meshes.add(Sphere::new(0.45));
        let count = ev.dust_count.max(1);
        let dc = ev.dust_color_rgb;
        for i in 0..count {
            let fi = i as f32;
            let frac = fi / count as f32;
            let angle = frac * std::f32::consts::TAU + ((i * 37) % 11) as f32 * 0.04;
            let jitter = ((i * 53 + 17) % 100) as f32 / 100.0;
            let speed = ev.dust_speed_min + jitter * (ev.dust_speed_max - ev.dust_speed_min);
            let start_r = 0.8 + jitter * 1.4;
            let up_speed = 1.4 + (1.0 - jitter) * 2.2;
            let dust_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(dc.0, dc.1, dc.2, ev.dust_alpha),
                perceptual_roughness: 0.98,
                alpha_mode: AlphaMode::Blend,
                unlit: false,
                ..default()
            });
            commands.spawn((
                BossRoarDustPuff {
                    timer: Timer::from_seconds(
                        ev.dust_lifetime_secs * (0.78 + jitter * 0.38),
                        TimerMode::Once,
                    ),
                    vel: Vec3::new(angle.cos() * speed, up_speed, angle.sin() * speed),
                    base_scale: 0.55 + jitter * 0.45,
                    max_scale: 1.9 + jitter * 1.5,
                    base_alpha: ev.dust_alpha,
                    mat_handle: dust_mat.clone(),
                },
                Mesh3d(dust_mesh.clone()),
                MeshMaterial3d(dust_mat),
                Transform::from_xyz(
                    ev.pos.x + angle.cos() * start_r,
                    ev.ground_y + 0.16,
                    ev.pos.z + angle.sin() * start_r,
                )
                .with_scale(Vec3::new(0.7, 0.45, 0.7)),
                NotShadowCaster,
            ));
        }
    }

    let dt_dur = time.delta();
    let dt = time.delta_secs();
    for (ent, mut tf, mut fx) in &mut wave_q {
        fx.timer.tick(dt_dur);
        if fx.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let p = fx.timer.fraction();
        let eased = 1.0 - (1.0 - p).powi(3);
        let r = 0.6 + eased * fx.max_radius;
        if fx.is_dome {
            tf.scale = Vec3::new(r, r * 0.52, r);
        } else {
            let h = (0.55 + p * 0.65).min(1.2);
            tf.scale = Vec3::new(r, h, r);
        }
        if let Some(mut mat) = materials.get_mut(&fx.mat_handle) {
            let fade = (1.0 - p).powi(2);
            mat.base_color.set_alpha(fx.base_alpha * fade);
        }
    }

    for (ent, mut tf, mut dust) in &mut dust_q {
        dust.timer.tick(dt_dur);
        if dust.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let p = dust.timer.fraction();
        let drag = (1.0 - 2.4 * dt).max(0.25);
        dust.vel.x *= drag;
        dust.vel.z *= drag;
        dust.vel.y = (dust.vel.y - 1.35 * dt).max(0.15);
        tf.translation += dust.vel * dt;
        let s = dust.base_scale + (dust.max_scale - dust.base_scale) * (1.0 - (1.0 - p).powi(2));
        tf.scale = Vec3::new(s, s * 0.62, s);
        if let Some(mut mat) = materials.get_mut(&dust.mat_handle) {
            let fade = (1.0 - p).powf(1.4);
            mat.base_color.set_alpha(dust.base_alpha * fade);
        }
    }
}

fn roshan_pit_fire_flicker_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    mut light_q: Query<(&RoshanPitFireLight, &mut PointLight)>,
    mut flame_q: Query<(&RoshanPitFireFlame, &mut Transform)>,
) {
    let fl = &config.map.roshan_pit.fire_lights;
    if !config.map.roshan_pit.enabled || !fl.enabled {
        return;
    }
    let t = time.elapsed_secs() * fl.flicker_speed;
    let amp = fl.flicker_amplitude_ratio;
    for (fire, mut light) in &mut light_q {
        let wave = (t + fire.phase).sin() * 0.60
            + (t * 2.13 + fire.phase * 1.7).sin() * 0.40;
        light.intensity = fire.base_intensity * (1.0 + wave * amp).max(0.25);
    }
    for (flame, mut tf) in &mut flame_q {
        let wave = (t * 1.35 + flame.phase).sin() * 0.65
            + (t * 2.75 + flame.phase * 1.9).cos() * 0.35;
        let stretch_y = 1.0 + wave * amp * 1.35;
        let squash_xz = 1.0 - wave * amp * 0.45;
        tf.scale = Vec3::new(
            flame.base_scale.x * squash_xz,
            flame.base_scale.y * stretch_y,
            flame.base_scale.z * squash_xz,
        );
    }
}

fn level_up_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Transform, &mut LevelUpVfx)>,
) {
    for (ent, mut tf, mut vfx) in &mut q {
        vfx.timer.tick(time.delta());
        let frac = vfx.timer.fraction();
        if vfx.is_ring {
            let s = 1.0 + frac * 2.2;
            tf.scale = Vec3::new(s, (1.0 - frac).max(0.05), s);
        } else {
            let s = (1.0 - frac).max(0.05);
            tf.scale = Vec3::new(s, 1.0 + frac * 0.4, s);
        }
        if vfx.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }
}


// -----------------------------------------------------------------------------
// سیستم ۴ فازی کلاینت: اتصال -> انتخاب هیرو (۳۰ ثانیه + GLB Idle) -> صفحه نبرد -> بازی
// -----------------------------------------------------------------------------

#[derive(Resource)]
struct ClientMatchFlow {
    your_slot: Option<usize>,
    snapshot: Option<MatchStateSnapshot>,
    preview_hero_index: usize,
    spawned_preview_hero_index: Option<usize>,
    map_loaded_reported: bool,
    prev_phase: Option<MatchPhase>,
    active_ticket_id: Option<String>,
    ticket_sent: bool,
}

impl ClientMatchFlow {
    fn current_phase(&self) -> MatchPhase {
        self.snapshot
            .as_ref()
            .map(|s| s.phase)
            .unwrap_or(MatchPhase::WaitingForPlayers)
    }

    fn is_in_game(&self) -> bool {
        self.current_phase() == MatchPhase::InGame
    }
}

#[derive(Component)]
struct MatchOverlayRoot;

#[derive(Component)]
struct MatchPhaseBadgeText;

#[derive(Component)]
struct MatchPhaseHeaderText;

#[derive(Component)]
struct MatchTurnBannerText;

#[derive(Component)]
struct MatchTimerText;

#[derive(Component)]
struct MatchTimerFillBar;

#[derive(Component)]
struct MatchDynamicContentRoot;

#[derive(Component)]
struct MatchBottomBarFill;

#[derive(Component)]
struct MatchBottomStatusText;

#[derive(Component)]
struct HeroSelectWorkspaceRoot;

#[derive(Component)]
struct HeroPickRowRoot;

#[derive(Component)]
struct HeroSpecsPanelRoot;

#[derive(Component)]
struct DraftStripRoot;

#[derive(Component)]
struct HeroPickButton {
    hero_index: usize,
}

#[derive(Component)]
struct HeroPickStatusBadge {
    hero_index: usize,
}

#[derive(Component)]
struct HeroLockInButton;

#[derive(Component)]
struct HeroLockInButtonText;

#[derive(Component)]
struct HeroPreviewRoot {
    weapon_kind: WeaponKind,
}

#[derive(Component)]
struct BattleShowcaseHero {
    slot_index: usize,
    weapon_kind: WeaponKind,
}

#[derive(Component)]
struct ShowcaseWeaponAttached;

#[derive(Component)]
struct HeroPreviewAnimStarted;

#[derive(Component)]
struct PulseAnimatedDot {
    phase_offset: f32,
}

#[derive(Component)]
struct RemotePlayerVisual {
    slot_index: usize,
    last_lower: String,
    last_upper: String,
}

#[derive(Component)]
struct RemoteLowerAnimPlayer {
    slot_index: usize,
}

#[derive(Component)]
struct RemoteUpperAnimPlayer {
    slot_index: usize,
}

#[derive(Component)]
struct RemoteWeaponAttached;

#[derive(Resource, Default)]
struct LatestRemotePlayers(Vec<RemotePlayerSnapshot>);

#[derive(Resource, Default)]
struct LatestCreeps(Vec<CreepSnapshot>);

#[derive(Resource, Default)]
struct LatestCouriers(Vec<CourierSnapshot>);

struct CachedHeroAnimGraph {
    graph_handle: Handle<AnimationGraph>,
    nodes: HashMap<String, AnimationNodeIndex>,
    durations: HashMap<String, f32>,
}

impl CachedHeroAnimGraph {
    fn get_or_fallback(&self, anim_name: &str, fallback: &str) -> AnimationNodeIndex {
        if let Some(&node) = self.nodes.get(anim_name) {
            return node;
        }
        if let Some(&fb) = self.nodes.get(fallback) {
            return fb;
        }
        *self.nodes.values().next().unwrap_or_else(|| {
            panic!("خطای بحرانی: گراف انیمیشن هیرو هیچ کلیپی ندارد!")
        })
    }
}

#[derive(Resource, Default)]
struct HeroModelAnimCache {
    gltf_handles: HashMap<String, Handle<Gltf>>,
    graphs: HashMap<String, CachedHeroAnimGraph>,
}

impl HeroModelAnimCache {
    fn ensure_loaded<'a>(
        &'a mut self,
        model_path: &str,
        asset_server: &AssetServer,
        gltf_assets: &Assets<Gltf>,
        clip_assets: &Assets<AnimationClip>,
        animation_graphs: &mut Assets<AnimationGraph>,
    ) -> Option<&'a CachedHeroAnimGraph> {
        if !self.graphs.contains_key(model_path) {
            let handle = self
                .gltf_handles
                .entry(model_path.to_string())
                .or_insert_with(|| asset_server.load(model_path.to_string()))
                .clone();
            if let Some(gltf) = gltf_assets.get(&handle) {
                let mut graph = AnimationGraph::new();
                let mut nodes = HashMap::new();
                let mut durations = HashMap::new();
                for (name, clip_h) in &gltf.named_animations {
                    let Some(clip) = clip_assets.get(clip_h) else {
                        return None;
                    };
                    let idx = graph.add_clip(clip_h.clone(), 1.0, graph.root);
                    nodes.insert(name.to_string(), idx);
                    durations.insert(name.to_string(), clip.duration());
                }
                let graph_handle = animation_graphs.add(graph);
                self.graphs.insert(
                    model_path.to_string(),
                    CachedHeroAnimGraph {
                        graph_handle,
                        nodes,
                        durations,
                    },
                );
            }
        }
        self.graphs.get(model_path)
    }
}

struct TeamCreepAnimGraph {
    graph_handle: Handle<AnimationGraph>,
    run_node: AnimationNodeIndex,
    idle_node: AnimationNodeIndex,
    fire_node: AnimationNodeIndex,
    roar_node: Option<AnimationNodeIndex>,
    die_node: AnimationNodeIndex,
}

struct CreepAnimSpec {
    model_path: String,
    anim_run: String,
    anim_idle: String,
    anim_fire: String,
    anim_roar: Option<String>,
    anim_die: String,
}

#[derive(Resource, Default)]
struct CreepModelAnimCache {
    specs: HashMap<String, CreepAnimSpec>,
    gltf_handles: HashMap<String, Handle<Gltf>>,
    graphs: HashMap<String, TeamCreepAnimGraph>,
}

impl CreepModelAnimCache {
    fn register(
        &mut self,
        key: &str,
        model_path: &str,
        anim_run: &str,
        anim_idle: &str,
        anim_fire: &str,
        anim_roar: Option<&str>,
        anim_die: &str,
        asset_server: &AssetServer,
    ) {
        self.specs.insert(
            key.to_string(),
            CreepAnimSpec {
                model_path: model_path.to_string(),
                anim_run: anim_run.to_string(),
                anim_idle: anim_idle.to_string(),
                anim_fire: anim_fire.to_string(),
                anim_roar: anim_roar.map(|s| s.to_string()),
                anim_die: anim_die.to_string(),
            },
        );
        self.gltf_handles
            .entry(model_path.to_string())
            .or_insert_with(|| asset_server.load(model_path.to_string()));
    }

    fn build_pending(
        &mut self,
        gltf_assets: &Assets<Gltf>,
        clip_assets: &Assets<AnimationClip>,
        animation_graphs: &mut Assets<AnimationGraph>,
    ) {
        for (key, spec) in &self.specs {
            if self.graphs.contains_key(key) {
                continue;
            }
            let Some(handle) = self.gltf_handles.get(&spec.model_path) else { continue };
            let Some(gltf) = gltf_assets.get(handle) else { continue };
            if !gltf
                .named_animations
                .values()
                .all(|clip_h| clip_assets.get(clip_h).is_some())
            {
                continue;
            }

            let mut graph = AnimationGraph::new();
            let mut nodes = HashMap::new();
            let mut sorted_names: Vec<String> = gltf
                .named_animations
                .keys()
                .map(|n| n.to_string())
                .collect();
            sorted_names.sort();
            for name in &sorted_names {
                if let Some(clip_h) = gltf.named_animations.get(name.as_str()) {
                    let node_idx = graph.add_clip(clip_h.clone(), 1.0, graph.root);
                    nodes.insert(name.clone(), node_idx);
                }
            }
            let first_sorted_node = sorted_names.first().and_then(|n| nodes.get(n)).copied();
            let find_node = |target: &str, fallbacks: &[&str]| -> AnimationNodeIndex {
                if let Some(&idx) = nodes.get(target) {
                    return idx;
                }
                for &fb in fallbacks {
                    if let Some(&idx) = nodes.get(fb) {
                        return idx;
                    }
                }
                first_sorted_node.unwrap_or_else(|| {
                    panic!("فایل GLB سرباز '{}' هیچ انیمیشنی ندارد!", spec.model_path)
                })
            };
            let run_node = find_node(&spec.anim_run, &["run", "run_forward", "walk_forward"]);
            let idle_node = find_node(&spec.anim_idle, &["idle", "fire"]);
            let fire_node = find_node(&spec.anim_fire, &["attack", "fire", "firing_rifle"]);
            let roar_node = spec
                .anim_roar
                .as_deref()
                .map(|r_name| find_node(r_name, &["roar", "idle"]));
            let die_node = find_node(&spec.anim_die, &["die", "die_1", "die_2"]);
            let graph_handle = animation_graphs.add(graph);
            self.graphs.insert(
                key.clone(),
                TeamCreepAnimGraph {
                    graph_handle,
                    run_node,
                    idle_node,
                    fire_node,
                    roar_node,
                    die_node,
                },
            );
        }
    }
}

#[derive(Resource, Default)]
struct LatestTopBarState {
    match_elapsed_secs: f32,
    current_weather: Option<WeatherKind>,
    dawn_total_kills: u32,
    dusk_total_kills: u32,
    heroes: Vec<TopBarHeroInfo>,
}

#[derive(Resource, Default)]
struct LatestTurrets(Vec<TurretSnapshot>);

#[derive(Resource, Default)]
struct LatestBarracks(Vec<BarracksSnapshot>);

#[derive(Resource, Default)]
struct LatestAncients(Vec<AncientSnapshot>);

#[derive(Resource, Default)]
struct LatestActiveTeleports(Vec<ActiveTeleportSnapshot>);

#[derive(Resource, Default)]
struct LatestMatchResult(Option<TeamId>);

const POST_MATCH_COUNTDOWN_SECS: f32 = 9.0;

#[derive(Resource)]
struct PostMatchFlowState {
    started: bool,
    countdown_secs: f32,
}

impl Default for PostMatchFlowState {
    fn default() -> Self {
        Self {
            started: false,
            countdown_secs: POST_MATCH_COUNTDOWN_SECS,
        }
    }
}

#[derive(SystemParam)]
struct SnapshotHudSyncParams<'w, 's> {
    hero_hud: ResMut<'w, LatestHeroSnapshot>,
    remote_players: ResMut<'w, LatestRemotePlayers>,
    creeps: ResMut<'w, LatestCreeps>,
    couriers: ResMut<'w, LatestCouriers>,
    top_bar: ResMut<'w, LatestTopBarState>,
    scoreboard: ResMut<'w, LatestScoreboard>,
    turrets: ResMut<'w, LatestTurrets>,
    barracks: ResMut<'w, LatestBarracks>,
    ancients: ResMut<'w, LatestAncients>,
    active_teleports: ResMut<'w, LatestActiveTeleports>,
    match_result: ResMut<'w, LatestMatchResult>,
    kill_feed: ResMut<'w, LatestHeroKillFeed>,
    chat_state: ResMut<'w, ChatUiState>,
    ping_state: ResMut<'w, ClientPingState>,
    minimap_root_q: Query<'w, 's, Entity, With<MinimapRoot>>,
    pause_state: ResMut<'w, LatestPauseState>,
    muzzle_query: Query<'w, 's, &'static GlobalTransform, With<MuzzlePoint>>,
    telemetry: ResMut<'w, ClientTelemetryState>,
    bullet_vfx_registry: Res<'w, BulletVfxRegistry>,
    fixed_time: Res<'w, Time<Fixed>>,
    fixed_history: ResMut<'w, FixedSoldierTransformHistory>,
    spectator: ResMut<'w, ClientSpectatorState>,
}

fn weapon_kind_short_badge(wk: WeaponKind) -> (&'static str, Color) {
    match wk {
        WeaponKind::AutomaticRifle => ("AR", Color::srgb(0.22, 0.78, 0.95)),
        WeaponKind::Sniper => ("SNP", Color::srgb(0.45, 0.92, 0.55)),
        WeaponKind::Shotgun => ("SHT", Color::srgb(0.95, 0.58, 0.22)),
        WeaponKind::Throwable => ("GRN", Color::srgb(0.95, 0.35, 0.35)),
        WeaponKind::Pistol => ("PST", Color::srgb(0.75, 0.78, 0.92)),
        WeaponKind::ElectricBeam => ("ELC", Color::srgb(0.32, 0.88, 1.0)),
        WeaponKind::FlameBeam => ("FLM", Color::srgb(1.0, 0.48, 0.15)),
        WeaponKind::SpinningBlade => ("BLD", Color::srgb(0.95, 0.25, 0.48)),
        WeaponKind::RicochetRail => ("RIC", Color::srgb(0.64, 0.30, 1.0)),
        WeaponKind::FractureBoulder => ("RCK", Color::srgb(0.96, 0.68, 0.26)),
        WeaponKind::DualImpactDart => ("BIO", Color::srgb(0.18, 0.96, 0.68)),
    }
}

#[allow(deprecated)]
fn spawn_match_overlay_ui(commands: &mut Commands, config: &GameConfig, asset_server: &AssetServer) {
    commands
        .spawn((
            MatchOverlayRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100),
                height: percent(100),
                padding: UiRect::axes(px(28.0), px(20.0)),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                row_gap: px(14.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.94)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: percent(100),
                    padding: UiRect::axes(px(18.0), px(12.0)),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(10.0)),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: px(16.0),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.22, 0.48, 0.68, 0.65)),
                BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.92)),
            ))
            .with_children(|hdr| {
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(14.0),
                    ..default()
                })
                .with_children(|left| {
                    left.spawn((
                        Node {
                            padding: UiRect::axes(px(10.0), px(5.0)),
                            border_radius: BorderRadius::all(px(6.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.12, 0.55, 0.72, 0.35)),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            MatchPhaseBadgeText,
                            Text::new("PHASE 1 / 3"),
                            TextFont { font_size: FontSize::Px(12.0), ..default() },
                            TextColor(Color::srgb(0.45, 0.92, 1.0)),
                        ));
                    });
                    left.spawn((
                        MatchPhaseHeaderText,
                        Text::new("CONNECTING TO ARENA..."),
                        TextFont { font_size: FontSize::Px(22.0), ..default() },
                        TextColor(Color::srgb(0.96, 0.98, 1.0)),
                    ));
                });

                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(16.0),
                    ..default()
                })
                .with_children(|right| {
                    right.spawn((
                        MatchTurnBannerText,
                        Text::new("SYNCING"),
                        TextFont { font_size: FontSize::Px(14.5), ..default() },
                        TextColor(Color::srgb(0.95, 0.84, 0.36)),
                    ));

                    right.spawn((
                        Node {
                            width: px(140.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(4.0),
                            align_items: AlignItems::FlexEnd,
                            ..default()
                        },
                    ))
                    .with_children(|tm| {
                        tm.spawn((
                            MatchTimerText,
                            Text::new("--"),
                            TextFont { font_size: FontSize::Px(15.0), ..default() },
                            TextColor(Color::srgb(0.92, 0.96, 1.0)),
                        ));
                        tm.spawn((
                            Node {
                                width: percent(100),
                                height: px(6.0),
                                border_radius: BorderRadius::all(px(3.0)),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.15, 0.20, 0.28, 0.95)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                MatchTimerFillBar,
                                Node {
                                    width: percent(100),
                                    height: percent(100),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.24, 0.85, 0.96)),
                            ));
                        });
                    });
                });
            });

            root.spawn((
                MatchDynamicContentRoot,
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: px(16.0),
                    ..default()
                },
            ));

            root.spawn((
                HeroSelectWorkspaceRoot,
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    row_gap: px(12.0),
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|hs| {
                hs.spawn(Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Stretch,
                    column_gap: px(20.0),
                    ..default()
                })
                .with_children(|cols| {
                    cols.spawn((
                        HeroPickRowRoot,
                        Node {
                            width: px(360.0),
                            padding: UiRect::all(px(14.0)),
                            border: UiRect::all(px(1.5)),
                            border_radius: BorderRadius::all(px(10.0)),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::SpaceBetween,
                            row_gap: px(10.0),
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.24, 0.45, 0.65, 0.55)),
                        BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.88)),
                    ))
                    .with_children(|list| {
                        list.spawn(Node {
                            width: percent(100),
                            flex_grow: 1.0,
                            min_height: px(0.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(7.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        })
                        .with_children(|cards| {
                            cards.spawn((
                                Text::new("HERO ROSTER"),
                                TextFont { font_size: FontSize::Px(13.0), ..default() },
                                TextColor(Color::srgb(0.55, 0.80, 0.98)),
                            ));

                            let icon_sz = config.hero_select_preview.roster_icon_size_px;
                            let icon_rad = config.main_menu.hero_icon_border_radius_px;
                            for (idx, hero) in config.heroes.iter().enumerate() {
                                let (w_tag, w_col) = weapon_kind_short_badge(hero.weapon.weapon_kind);
                                let team_col = if hero.team == TeamId::Dawn {
                                    Color::srgb(0.18, 0.88, 0.62)
                                } else {
                                    Color::srgb(0.95, 0.34, 0.34)
                                };
                                let portrait_handle: Handle<Image> = asset_server.load(hero.portrait_path.clone());
                                cards.spawn((
                                    UiButton,
                                    Hovered::default(),
                                    HeroPickButton { hero_index: idx },
                                    Node {
                                        width: percent(100),
                                        padding: UiRect::all(px(8.0)),
                                        border: UiRect::all(px(1.5)),
                                        border_radius: BorderRadius::all(px(8.0)),
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        justify_content: JustifyContent::SpaceBetween,
                                        column_gap: px(10.0),
                                        ..default()
                                    },
                                    BorderColor::all(Color::srgba(0.28, 0.42, 0.58, 0.65)),
                                    BackgroundColor(Color::srgba(0.08, 0.12, 0.18, 0.92)),
                                ))
                                .with_children(|btn| {
                                    btn.spawn(Node {
                                        flex_direction: FlexDirection::Row,
                                        align_items: AlignItems::Center,
                                        column_gap: px(10.0),
                                        ..default()
                                    })
                                    .with_children(|left| {
                                        left.spawn((
                                            Node {
                                                width: px(4.0),
                                                height: px(icon_sz),
                                                border_radius: BorderRadius::all(px(2.0)),
                                                ..default()
                                            },
                                            BackgroundColor(team_col),
                                        ));
                                        left.spawn((
                                            Node {
                                                width: px(icon_sz),
                                                height: px(icon_sz),
                                                border: UiRect::all(px(1.5)),
                                                border_radius: BorderRadius::all(px(icon_rad)),
                                                overflow: Overflow::clip(),
                                                ..default()
                                            },
                                            BorderColor::all(w_col.with_alpha(0.85)),
                                            BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.95)),
                                        ))
                                        .with_children(|ic| {
                                            ic.spawn((
                                                ImageNode::new(portrait_handle),
                                                Node {
                                                    width: percent(100),
                                                    height: percent(100),
                                                    ..default()
                                                },
                                            ));
                                        });
                                        left.spawn(Node {
                                            flex_direction: FlexDirection::Column,
                                            row_gap: px(2.0),
                                            ..default()
                                        })
                                        .with_children(|info| {
                                            info.spawn((
                                                Text::new(format!("{} [{}]", hero.display_name, w_tag)),
                                                TextFont { font_size: FontSize::Px(13.5), ..default() },
                                                TextColor(Color::srgb(0.95, 0.98, 1.0)),
                                            ));
                                            info.spawn((
                                                Text::new(format!(
                                                    "HP {:.0} | DMG {:.0} | RNG {:.0}m",
                                                    hero.max_hp, hero.weapon.damage, hero.weapon.max_range
                                                )),
                                                TextFont { font_size: FontSize::Px(11.0), ..default() },
                                                TextColor(Color::srgb(0.68, 0.78, 0.88)),
                                            ));
                                        });
                                    });

                                    btn.spawn((
                                        HeroPickStatusBadge { hero_index: idx },
                                        Text::new("READY"),
                                        TextFont { font_size: FontSize::Px(10.5), ..default() },
                                        TextColor(Color::srgb(0.35, 0.88, 0.65)),
                                    ));
                                });
                            }
                        });

                        list.spawn((
                            UiButton,
            Hovered::default(),
                            HeroLockInButton,
                            Node {
                                width: percent(100),
                                height: px(46.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(px(2.0)),
                                border_radius: BorderRadius::all(px(8.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgb(0.22, 0.92, 0.58)),
                            BackgroundColor(Color::srgb(0.10, 0.45, 0.28)),
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                HeroLockInButtonText,
                                Text::new("LOCK IN HERO"),
                                TextFont { font_size: FontSize::Px(16.0), ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                    });

                    cols.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: percent(100),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::FlexEnd,
                            align_items: AlignItems::Center,
                            padding: UiRect::bottom(px(10.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|stage| {
                        stage.spawn((
                            Node {
                                padding: UiRect::axes(px(14.0), px(6.0)),
                                border: UiRect::all(px(1.0)),
                                border_radius: BorderRadius::all(px(16.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.32, 0.68, 0.92, 0.45)),
                            BackgroundColor(Color::srgba(0.04, 0.08, 0.14, 0.72)),
                            Pickable::IGNORE,
                        ))
                        .with_children(|pill| {
                            pill.spawn((
                                Text::new("HOLD LEFT MOUSE & DRAG TO ROTATE HERO 360"),
                                TextFont { font_size: FontSize::Px(11.0), ..default() },
                                TextColor(Color::srgb(0.72, 0.86, 0.98)),
                            ));
                        });
                    });

                    cols.spawn((
                        HeroSpecsPanelRoot,
                        Node {
                            width: px(424.0),
                            max_height: vh(78.0),
                            padding: UiRect::all(px(16.0)),
                            border: UiRect::all(px(1.0)),
                            border_radius: BorderRadius::all(px(6.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(11.0),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.22, 0.27, 0.34, 0.85)),
                        BackgroundColor(Color::srgba(0.055, 0.075, 0.098, 0.94)),
                    ));
                });

                hs.spawn((
                    DraftStripRoot,
                    Node {
                        width: percent(100),
                        padding: UiRect::axes(px(12.0), px(8.0)),
                        border: UiRect::all(px(1.2)),
                        border_radius: BorderRadius::all(px(8.0)),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        column_gap: px(8.0),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.22, 0.40, 0.58, 0.55)),
                    BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.88)),
                ));
            });

            // Floating hover pop-up card for Hero Select minimal panel (anchored left of right panel)
            root.spawn((
                HeroSelectTooltipPopup,
                Pickable::IGNORE,
                GlobalZIndex(260),
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    right: px(452.0),
                    bottom: px(106.0),
                    width: px(348.0),
                    padding: UiRect::all(px(14.0)),
                    border: UiRect {
                        left: px(1.0),
                        right: px(1.0),
                        top: px(3.0),
                        bottom: px(1.0),
                    },
                    border_radius: BorderRadius::all(px(6.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.0),
                    ..default()
                },
                BorderColor::all(Color::srgb(0.78, 0.64, 0.36)),
                BackgroundColor(Color::srgba(0.050, 0.068, 0.090, 0.97)),
            ))
            .with_children(|tt| {
                tt.spawn((
                    HeroSelectTooltipTitle,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(14.5), ..default() },
                    TextColor(Color::srgb(0.95, 0.97, 0.99)),
                ));
                tt.spawn((
                    HeroSelectTooltipSub,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(11.0), ..default() },
                    TextColor(Color::srgb(0.80, 0.67, 0.38)),
                ));
                tt.spawn((
                    Node {
                        width: percent(100),
                        height: px(1.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.26, 0.32, 0.40, 0.65)),
                ));
                tt.spawn((
                    HeroSelectTooltipBody,
                    Text::new(""),
                    TextFont { font_size: FontSize::Px(11.5), ..default() },
                    TextColor(Color::srgb(0.82, 0.87, 0.92)),
                ));
            });

            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6.0),
                    ..default()
                },
            ))
            .with_children(|ftr| {
                ftr.spawn((
                    Node {
                        width: percent(100),
                        height: px(6.0),
                        border_radius: BorderRadius::all(px(3.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.12, 0.16, 0.24, 0.90)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        MatchBottomBarFill,
                        Node {
                            width: percent(0),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.22, 0.86, 0.95)),
                    ));
                });

                ftr.spawn((
                    MatchBottomStatusText,
                    Text::new("SIMORGH MOBA  •  SERVER AUTHORITATIVE DRAFT & BATTLE"),
                    TextFont { font_size: FontSize::Px(12.0), ..default() },
                    TextColor(Color::srgba(0.68, 0.78, 0.88, 0.85)),
                ));
            });
        });
}

fn client_lobby_sync_system(
    mut config: ResMut<GameConfig>,
    mut items_config: ResMut<ItemsConfig>,
    local_override: Res<LocalConfigOverride>,
    mut shop_ui: ResMut<ShopUiState>,
    hero_hud: Res<LatestHeroSnapshot>,
    mut net: ResMut<ClientNetwork>,
    mut match_flow: ResMut<ClientMatchFlow>,
    anim_assets: Option<Res<SoldierAnimationAssets>>,
    soldier_loaded: Query<(), With<SoldierMarker>>,
) {
    if !match_flow.ticket_sent && net.client.is_connected() {
        if let Some(ref ticket_id) = match_flow.active_ticket_id {
            if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::Authenticate {
                ticket_id: ticket_id.clone(),
            }) {
                net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
                match_flow.ticket_sent = true;
            }
        } else {
            match_flow.ticket_sent = true;
        }
    }

    while let Some(bytes) = net.client.receive_message(CHANNEL_RELIABLE_LOBBY) {
        if let Ok(pkt) = bincode::deserialize::<ServerLobbyPacket>(&bytes) {
            match pkt {
                ServerLobbyPacket::MatchState(msg) => {
                    match_flow.your_slot = if msg.your_slot == usize::MAX {
                        None
                    } else {
                        Some(msg.your_slot)
                    };
                    match_flow.snapshot = Some(msg.state);
                }
                ServerLobbyPacket::SyncConfigs {
                    game_config: mut srv_cfg,
                    items_config: srv_items,
                } => {
                    if !local_override.has_local_config {
                        srv_cfg.network.server_bind_addr = config.network.server_bind_addr.clone();
                        srv_cfg.network.server_public_addr = config.network.server_public_addr.clone();
                        srv_cfg.network.client_bind_addr = config.network.client_bind_addr.clone();
                        srv_cfg.network.client_id = config.network.client_id;
                        srv_cfg.network.private_key = config.network.private_key;
                        *config = srv_cfg;
                    }
                    if !local_override.has_local_items {
                        *items_config = srv_items;
                        shop_ui.dirty = true;
                    }
                }
            }
        }
    }

    let desired_model = resolve_local_selected_hero(&config, &match_flow, &hero_hud)
        .map(|h| h.model_path.as_str())
        .unwrap_or(config.animations.model_path.as_str());
    let hero_model_ready = anim_assets
        .as_ref()
        .is_some_and(|a| a.model_path == desired_model)
        && !soldier_loaded.is_empty();

    if match_flow.current_phase() == MatchPhase::BattleLoading
        && !match_flow.map_loaded_reported
        && hero_model_ready
    {
        if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::ReportMapLoaded) {
            net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
            match_flow.map_loaded_reported = true;
        }
    }
}

fn spawn_showcase_weapon_on_hand(
    commands: &mut Commands,
    root_ent: Entity,
    hand_ent: Entity,
    weapon_model: Option<&moba_shared::WeaponModelDef>,
    asset_server: &AssetServer,
    tuner: &moba_shared::WeaponTunerConfig,
) {
    if let Some(wm) = weapon_model {
        assert!(
            custom_glb_exists(&wm.model_path),
            "خطای بحرانی: فایل مدل GLB سلاح پیش‌نمایش '{}' پیدا نشد!",
            wm.model_path
        );
        let mut glb = glb_model_bundle(asset_server, &wm.model_path, &wm.model_transform);
        glb.1 = model_transform_to_bevy(&wm.model_transform);
        commands
            .entity(hand_ent)
            .insert(ShowcaseWeaponAttached)
            .with_children(|parent| {
                parent
                    .spawn((
                        HorizontalWeaponAlign {
                            root_entity: root_ent,
                            hand_entity: hand_ent,
                        },
                        Transform::from_scale(Vec3::splat(tuner.initial_scale)),
                        Visibility::Visible,
                    ))
                    .with_children(|w| {
                        w.spawn(glb);
                    });
            });
    }
}

#[derive(SystemParam)]
struct ShowcaseAssetsParams<'w, 's> {
    asset_server: Res<'w, AssetServer>,
    gltf_assets: Res<'w, Assets<Gltf>>,
    clip_assets: Res<'w, Assets<AnimationClip>>,
    animation_graphs: ResMut<'w, Assets<AnimationGraph>>,
    hero_anim_cache: ResMut<'w, HeroModelAnimCache>,
    children_query: Query<'w, 's, &'static Children>,
    hand_query: Query<'w, 's, (Entity, &'static Name), Without<ShowcaseWeaponAttached>>,
    anim_player_query: Query<'w, 's, (Entity, &'static mut AnimationPlayer, Option<&'static AnimationGraphHandle>)>,
}

#[derive(Component)]
struct HeroSelectStageProp;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hero_preview_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut mouse_motion: MessageReader<MouseMotion>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    mut match_flow: ResMut<ClientMatchFlow>,
    mut camera_query: Query<(&mut Transform, &mut Projection), With<MobaCamera>>,
    mut preview_query: Query<(Entity, &mut Transform, &HeroPreviewRoot), Without<MobaCamera>>,
    battle_query: Query<(Entity, &BattleShowcaseHero), (Without<MobaCamera>, Without<HeroPreviewRoot>)>,
    stage_prop_q: Query<Entity, With<HeroSelectStageProp>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut sc: ShowcaseAssetsParams,
    mut spawned_battle_sig: Local<Option<String>>,
    mut preview_yaw_rad: Local<f32>,
) {
    let phase = match_flow.current_phase();
    let now = time.elapsed_secs();
    let hs_cfg = &config.hero_select_preview;

    if phase != MatchPhase::HeroSelect {
        mouse_motion.clear();
        for (ent, _, _) in &preview_query {
            safe_despawn(&mut commands, ent);
        }
        for ent in &stage_prop_q {
            safe_despawn(&mut commands, ent);
        }
        match_flow.spawned_preview_hero_index = None;
        if let Ok((_, mut proj)) = camera_query.single_mut() {
            if let Projection::Perspective(ref mut persp) = *proj {
                let target_fov = hs_cfg.gameplay_fov_deg.to_radians();
                if (persp.fov - target_fov).abs() > 1e-4 {
                    persp.fov = target_fov;
                }
            }
        }
    }

    if phase != MatchPhase::BattleLoading {
        for (ent, _) in &battle_query {
            safe_despawn(&mut commands, ent);
        }
        *spawned_battle_sig = None;
    }

    if phase == MatchPhase::HeroSelect {
        let preview_origin = Vec3::new(
            hs_cfg.stage_origin.0,
            hs_cfg.stage_origin.1,
            hs_cfg.stage_origin.2,
        );
        let hero = config.active_hero(match_flow.preview_hero_index);

        // Telephoto portrait framing (eliminates wide-angle facial distortion & steep downward tilt)
        if let Ok((mut cam_tf, mut proj)) = camera_query.single_mut() {
            if let Projection::Perspective(ref mut persp) = *proj {
                let target_fov = hs_cfg.camera_fov_deg.to_radians();
                if (persp.fov - target_fov).abs() > 1e-4 {
                    persp.fov = target_fov;
                }
            }
            let cam_pos = preview_origin
                + Vec3::new(
                    hs_cfg.camera_offset.0,
                    hs_cfg.camera_offset.1,
                    hs_cfg.camera_offset.2,
                );
            let look_target =
                preview_origin + Vec3::Y * (hs_cfg.look_at_height_ratio * hero.hero_scale);
            *cam_tf = Transform::from_translation(cam_pos).looking_at(look_target, Vec3::Y);
        }

        // Studio Key + Rim lighting and sleek showcase pedestal ring (spawned once during HeroSelect)
        if stage_prop_q.is_empty() {
            commands.spawn((
                HeroSelectStageProp,
                PointLight {
                    color: Color::srgb(1.0, 0.96, 0.90),
                    intensity: 420_000.0,
                    range: 20.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(preview_origin + Vec3::new(2.6, 3.2, 4.4)),
            ));
            commands.spawn((
                HeroSelectStageProp,
                PointLight {
                    color: Color::srgb(0.32, 0.78, 1.0),
                    intensity: 260_000.0,
                    range: 18.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(preview_origin + Vec3::new(-3.2, 2.8, -2.6)),
            ));
            commands.spawn((
                HeroSelectStageProp,
                Mesh3d(meshes.add(Cylinder::new(1.55, 0.14))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.05, 0.08, 0.13),
                    metallic: 0.75,
                    perceptual_roughness: 0.28,
                    ..default()
                })),
                Transform::from_translation(preview_origin + Vec3::new(0.0, -0.07, 0.0)),
            ));
            commands.spawn((
                HeroSelectStageProp,
                Mesh3d(meshes.add(Torus::new(1.48, 1.58))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.18, 0.82, 0.98),
                    emissive: LinearRgba::rgb(0.35, 1.95, 2.60),
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(preview_origin + Vec3::new(0.0, 0.01, 0.0)),
            ));
        }

        if match_flow.spawned_preview_hero_index != Some(match_flow.preview_hero_index) {
            for (ent, _, _) in &preview_query {
                safe_despawn(&mut commands, ent);
            }
            *preview_yaw_rad = hs_cfg.initial_yaw_deg.to_radians();
            let gltf_scene = sc.asset_server.load(format!("{}#Scene0", hero.model_path));
            commands.spawn((
                HeroPreviewRoot {
                    weapon_kind: hero.weapon.weapon_kind,
                },
                WorldAssetRoot(gltf_scene),
                Transform::from_translation(preview_origin)
                    .with_rotation(Quat::from_rotation_y(*preview_yaw_rad))
                    .with_scale(Vec3::splat(hero.hero_scale)),
            ));
            match_flow.spawned_preview_hero_index = Some(match_flow.preview_hero_index);
            return;
        }

        // Interactive 360-deg mouse drag rotation when dragging in the open center stage
        let mut drag_dx = 0.0_f32;
        for ev in mouse_motion.read() {
            drag_dx += ev.delta.x;
        }
        let pointer_in_center = window_q
            .single()
            .ok()
            .and_then(|w| {
                w.cursor_position()
                    .map(|p| p.x > 395.0 && p.x < (w.width() - 455.0))
            })
            .unwrap_or(false);
        if mouse.pressed(MouseButton::Left) && pointer_in_center && drag_dx.abs() > 0.01 {
            *preview_yaw_rad += drag_dx * hs_cfg.drag_rotate_sensitivity;
        } else if hs_cfg.auto_rotate_speed_rad.abs() > 1e-5 {
            *preview_yaw_rad += hs_cfg.auto_rotate_speed_rad * time.delta_secs();
        }

        let cached_opt = sc.hero_anim_cache.ensure_loaded(
            &hero.model_path,
            &sc.asset_server,
            &sc.gltf_assets,
            &sc.clip_assets,
            &mut sc.animation_graphs,
        );

        for (root_ent, mut tf, prev_root) in &mut preview_query {
            tf.rotation = Quat::from_rotation_y(*preview_yaw_rad);
            for desc in sc.children_query.iter_descendants(root_ent) {
                if let Some(assets) = cached_opt {
                    let idle_node = assets.get_or_fallback("idle", "rifle_aiming_idle");
                    if let Ok((p_ent, mut player, graph_opt)) = sc.anim_player_query.get_mut(desc) {
                        if graph_opt.map_or(true, |g| g.0 != assets.graph_handle) {
                            commands
                                .entity(p_ent)
                                .insert((AnimationGraphHandle(assets.graph_handle.clone()), HeroPreviewAnimStarted));
                        }
                        if !player.is_playing_animation(idle_node) {
                            player.play(idle_node).repeat();
                        }
                    }
                }
                if let Ok((h_ent, name)) = sc.hand_query.get(desc) {
                    let n = name.as_str().to_lowercase();
                    let is_left = n.contains("left") || n.contains("_l") || n.contains(".l") || n.contains("l_");
                    let is_hand = n.contains("hand") || n.contains("wrist") || n.contains("palm");
                    let is_finger = n.contains("thumb") || n.contains("index") || n.contains("middle")
                        || n.contains("ring") || n.contains("pinky") || n.contains("finger") || n.contains("twist");
                    if is_hand && is_left && !is_finger {
                        let wm = config
                            .heroes
                            .iter()
                            .find(|h| h.weapon.weapon_kind == prev_root.weapon_kind)
                            .map(|h| &h.weapon_models.primary);
                        spawn_showcase_weapon_on_hand(
                            &mut commands,
                            root_ent,
                            h_ent,
                            wm,
                            &sc.asset_server,
                            &config.weapon_tuner,
                        );
                    }
                }
            }
        }
        return;
    }

    if phase == MatchPhase::BattleLoading {
        let Some(snap) = match_flow.snapshot.as_ref() else { return };
        let stage_origin = Vec3::new(0.0, 2.4, 0.0);
        if let Ok((mut cam_tf, _)) = camera_query.single_mut() {
            let sway = (now * 0.45).sin() * 1.1;
            let cam_pos = stage_origin + Vec3::new(sway, 2.35, 8.6);
            *cam_tf = Transform::from_translation(cam_pos).looking_at(stage_origin + Vec3::Y * 0.95, Vec3::Y);
        }

        let sig: String = snap
            .players
            .iter()
            .map(|p| format!("{}:{}", p.slot_index, p.selected_hero_id.as_deref().unwrap_or("")))
            .collect::<Vec<_>>()
            .join("|");

        if spawned_battle_sig.as_deref() != Some(sig.as_str()) {
            for (ent, _) in &battle_query {
                safe_despawn(&mut commands, ent);
            }
            let dawn_list: Vec<_> = snap.players.iter().filter(|p| p.team == TeamId::Dawn).collect();
            let dusk_list: Vec<_> = snap.players.iter().filter(|p| p.team == TeamId::Dusk).collect();

            for (team_idx, list) in [(0, dawn_list), (1, dusk_list)] {
                let count = list.len().max(1);
                for (i, p) in list.iter().enumerate() {
                    let hero = p
                        .selected_hero_id
                        .as_deref()
                        .map(|id| config.hero_by_id(id))
                        .unwrap_or_else(|| config.active_hero(0));
                    let z_off = ((i as f32) - (count as f32 - 1.0) * 0.5) * 2.1;
                    let x_off = if team_idx == 0 { -2.8 - (i as f32) * 0.35 } else { 2.8 + (i as f32) * 0.35 };
                    let yaw = if team_idx == 0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
                    let gltf_scene = sc.asset_server.load(format!("{}#Scene0", hero.model_path));
                    commands.spawn((
                        BattleShowcaseHero {
                            slot_index: p.slot_index,
                            weapon_kind: hero.weapon.weapon_kind,
                        },
                        WorldAssetRoot(gltf_scene),
                        Transform::from_translation(stage_origin + Vec3::new(x_off, 0.0, z_off))
                            .with_rotation(Quat::from_rotation_y(yaw))
                            .with_scale(Vec3::splat(hero.hero_scale)),
                    ));
                }
            }
            *spawned_battle_sig = Some(sig);
            return;
        }

        for (root_ent, b_hero) in &battle_query {
            let hero = snap
                .players
                .get(b_hero.slot_index)
                .and_then(|p| p.selected_hero_id.as_deref())
                .map(|id| config.hero_by_id(id))
                .unwrap_or_else(|| config.active_hero(0));

            let cached_opt = sc.hero_anim_cache.ensure_loaded(
                &hero.model_path,
                &sc.asset_server,
                &sc.gltf_assets,
                &sc.clip_assets,
                &mut sc.animation_graphs,
            );

            for desc in sc.children_query.iter_descendants(root_ent) {
                if let Some(assets) = cached_opt {
                    let aim_node = assets.get_or_fallback("rifle_aiming_idle", "idle");
                    if let Ok((p_ent, mut player, graph_opt)) = sc.anim_player_query.get_mut(desc) {
                        if graph_opt.map_or(true, |g| g.0 != assets.graph_handle) {
                            commands
                                .entity(p_ent)
                                .insert((AnimationGraphHandle(assets.graph_handle.clone()), HeroPreviewAnimStarted));
                        }
                        if !player.is_playing_animation(aim_node) {
                            player.play(aim_node).repeat();
                        }
                    }
                }
                if let Ok((h_ent, name)) = sc.hand_query.get(desc) {
                    let n = name.as_str().to_lowercase();
                    let is_left = n.contains("left") || n.contains("_l") || n.contains(".l") || n.contains("l_");
                    let is_hand = n.contains("hand") || n.contains("wrist") || n.contains("palm");
                    let is_finger = n.contains("thumb") || n.contains("index") || n.contains("middle")
                        || n.contains("ring") || n.contains("pinky") || n.contains("finger") || n.contains("twist");
                    if is_hand && is_left && !is_finger {
                        let wm = config
                            .heroes
                            .iter()
                            .find(|h| h.weapon.weapon_kind == b_hero.weapon_kind)
                            .map(|h| &h.weapon_models.primary);
                        spawn_showcase_weapon_on_hand(
                            &mut commands,
                            root_ent,
                            h_ent,
                            wm,
                            &sc.asset_server,
                            &config.weapon_tuner,
                        );
                    }
                }
            }
        }
    }
}

#[allow(dead_code)]
fn spawn_stat_bar_row(
    parent: &mut ChildSpawnerCommands,
    tag: &str,
    label: &str,
    value_txt: String,
    ratio: f32,
    accent: Color,
) {
    parent
        .spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(3.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|top| {
                top.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(6.0),
                    ..default()
                })
                .with_children(|lbl| {
                    lbl.spawn((
                        Node {
                            width: px(24.0),
                            height: px(16.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(px(4.0)),
                            ..default()
                        },
                        BackgroundColor(accent.with_alpha(0.24)),
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new(tag),
                            TextFont { font_size: FontSize::Px(9.5), ..default() },
                            TextColor(accent),
                        ));
                    });
                    lbl.spawn((
                        Text::new(label),
                        TextFont { font_size: FontSize::Px(11.5), ..default() },
                        TextColor(Color::srgb(0.76, 0.84, 0.92)),
                    ));
                });

                top.spawn((
                    Text::new(value_txt),
                    TextFont { font_size: FontSize::Px(11.0), ..default() },
                    TextColor(Color::srgb(0.95, 0.98, 1.0)),
                ));
            });

            row.spawn((
                Node {
                    width: percent(100),
                    height: px(5.0),
                    border_radius: BorderRadius::all(px(3.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.12, 0.16, 0.24, 0.9)),
            ))
            .with_children(|track| {
                track.spawn((
                    Node {
                        width: percent((ratio.clamp(0.04, 1.0)) * 100.0),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(accent),
                ));
            });
        });
}


#[derive(Resource, Default)]
struct WeaponShowcaseStudio {
    initialized: bool,
    primary_image: Handle<Image>,
    pistol_image: Handle<Image>,
    spawned_hero_index: Option<usize>,
    yaw_rad: f32,
}

#[derive(Component)]
struct WeaponShowcaseCamera {
    is_pistol: bool,
}

#[derive(Component)]
struct WeaponShowcaseModelRoot {
    is_pistol: bool,
    base_pos: Vec3,
}

#[derive(Component, Clone)]
struct HeroSelectTooltipTrigger {
    title: String,
    subtitle: String,
    body: String,
    accent: Color,
}

#[derive(Component)]
struct HeroSelectTooltipPopup;

#[derive(Component)]
struct HeroSelectTooltipTitle;

#[derive(Component)]
struct HeroSelectTooltipSub;

#[derive(Component)]
struct HeroSelectTooltipBody;

fn hero_archetype_label(wk: WeaponKind) -> &'static str {
    match wk {
        WeaponKind::AutomaticRifle => "ASSAULT  |  AUTO RIFLE",
        WeaponKind::Sniper => "MARKSMAN  |  SNIPER",
        WeaponKind::Shotgun => "VANGUARD  |  SHOTGUN",
        WeaponKind::Throwable => "ORDNANCE  |  THROWABLE",
        WeaponKind::ElectricBeam => "SPECIALIST  |  ARC BEAM",
        WeaponKind::FlameBeam => "BREAKER  |  FLAMETHROWER",
        WeaponKind::SpinningBlade => "SKIRMISHER  |  RAZOR DISC",
        WeaponKind::RicochetRail => "TACTICIAN  |  RICOCHET RAIL",
        WeaponKind::FractureBoulder => "TANK  |  BOULDER",
        WeaponKind::DualImpactDart => "SUPPORT  |  BIO DART",
        WeaponKind::Pistol => "OPERATIVE  |  SIDEARM",
    }
}

fn format_env_modifier_compact(m: &moba_shared::HeroEnvironmentStatModifier) -> String {
    let mut parts: Vec<String> = Vec::new();
    if m.move_speed_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Move", m.move_speed_pct * 100.0)); }
    if m.primary_fire_rate_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Pri Rate", m.primary_fire_rate_pct * 100.0)); }
    if m.primary_damage_bonus.abs() > 1e-4 { parts.push(format!("{:+.0} Pri Dmg", m.primary_damage_bonus)); }
    if m.primary_reload_speed_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Pri Rel", m.primary_reload_speed_pct * 100.0)); }
    if m.primary_magazine_bonus != 0 { parts.push(format!("{:+} Pri Mag", m.primary_magazine_bonus)); }
    if m.primary_range_bonus.abs() > 1e-4 { parts.push(format!("{:+.0}m Pri Rng", m.primary_range_bonus)); }
    if m.pistol_fire_rate_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Pst Rate", m.pistol_fire_rate_pct * 100.0)); }
    if m.pistol_damage_bonus.abs() > 1e-4 { parts.push(format!("{:+.0} Pst Dmg", m.pistol_damage_bonus)); }
    if m.hp_regen_bonus.abs() > 1e-4 { parts.push(format!("{:+.1} HP/s", m.hp_regen_bonus)); }
    if m.stamina_regen_bonus.abs() > 1e-4 { parts.push(format!("{:+.1} Stm/s", m.stamina_regen_bonus)); }
    if m.max_hp_bonus.abs() > 1e-4 { parts.push(format!("{:+.0} Max HP", m.max_hp_bonus)); }
    if m.max_stamina_bonus.abs() > 1e-4 { parts.push(format!("{:+.0} Max Stm", m.max_stamina_bonus)); }
    if m.armor_bonus.abs() > 1e-4 { parts.push(format!("{:+.1} Armor", m.armor_bonus)); }
    if m.grenade_power_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Grn Pwr", m.grenade_power_pct * 100.0)); }
    if m.grenade_duration_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Grn Dur", m.grenade_duration_pct * 100.0)); }
    if m.grenade_aoe_bonus.abs() > 1e-4 { parts.push(format!("{:+.1}m Grn AoE", m.grenade_aoe_bonus)); }
    if m.grenade_max_charges_bonus != 0 { parts.push(format!("{:+} Grn Chg", m.grenade_max_charges_bonus)); }
    if m.grenade_recharge_speed_pct.abs() > 1e-4 { parts.push(format!("{:+.0}% Grn CD", m.grenade_recharge_speed_pct * 100.0)); }
    if m.vision_range_bonus.abs() > 1e-4 { parts.push(format!("{:+.1}m Vision", m.vision_range_bonus)); }
    if parts.is_empty() {
        "Neutral".to_string()
    } else {
        parts.join(", ")
    }
}

fn spawn_dota_vital_bar(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    value_text: String,
    regen_text: String,
    fill_color: Color,
) {
    parent
        .spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            row_gap: px(3.0),
            ..default()
        })
        .with_children(|col| {
            col.spawn((
                Text::new(label),
                TextFont { font_size: FontSize::Px(9.5), ..default() },
                TextColor(Color::srgb(0.56, 0.62, 0.69)),
            ));
            col.spawn((
                Node {
                    width: percent(100),
                    height: px(22.0),
                    padding: UiRect::axes(px(10.0), px(2.0)),
                    border_radius: BorderRadius::all(px(3.0)),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(fill_color),
            ))
            .with_children(|bar| {
                bar.spawn((
                    Text::new(value_text),
                    TextFont { font_size: FontSize::Px(13.0), ..default() },
                    TextColor(Color::WHITE),
                ));
                bar.spawn((
                    Text::new(regen_text),
                    TextFont { font_size: FontSize::Px(11.0), ..default() },
                    TextColor(Color::srgba(0.92, 0.98, 0.94, 0.92)),
                ));
            });
        });
}

fn describe_primary_weapon_mechanic(h: &moba_shared::HeroDef) -> (String, String) {
    let w = &h.weapon;
    match w.weapon_kind {
        WeaponKind::AutomaticRifle => (
            "ASSAULT RIFLE".to_string(),
            format!(
                "Balanced automatic rifle dealing {:.0} dmg at {:.0}m range.\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s | Speed: {:.0} m/s",
                w.damage, w.max_range, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs, w.projectile_speed
            ),
        ),
        WeaponKind::Sniper => (
            "FROST RAIL SNIPER".to_string(),
            format!(
                "High-velocity ({:.0} m/s) long-range rounds dealing {:.0} dmg up to {:.0}m.\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s\nPairs with Vision Steal to snipe from Fog of War.",
                w.projectile_speed, w.damage, w.max_range, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs
            ),
        ),
        WeaponKind::Shotgun => (
            "SCATTER SHOTGUN".to_string(),
            format!(
                "Fires {} pellets ({:.0} dmg each, {:.0} total) at close range ({:.0}m).\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s",
                w.pellets_per_shot, w.damage, w.damage * w.pellets_per_shot as f32, w.max_range, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs
            ),
        ),
        WeaponKind::Throwable => {
            if w.toxic_pool_duration_secs > 0.0 {
                (
                    "TOXIC FLASK".to_string(),
                    format!(
                        "Lobs acid creating a {:.1}m toxic pool for {:.1}s ({:.0} DPS, -{:.0}% slow).\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s | Range: {:.0}m",
                        w.aoe_radius, w.toxic_pool_duration_secs, w.toxic_pool_dps, w.toxic_slow_ratio * 100.0, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs, w.max_range
                    ),
                )
            } else {
                (
                    "MORTAR LAUNCHER".to_string(),
                    format!(
                        "Arcing {:.1}m AoE blast dealing {:.0} dmg. Detonates Blast Mark stacks!\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s | Range: {:.0}m",
                        w.aoe_radius, w.damage, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs, w.max_range
                    ),
                )
            }
        }
        WeaponKind::ElectricBeam => (
            "ARC BEAM".to_string(),
            format!(
                "Continuous {:.0} DPS beam ({:.0} charge) slowing enemy fire rate by {:.0}%.\nRange: {:.0}m | Reload: {:.1}s\nConducts through Static Conduit stacks to chain lightning.",
                w.beam_dps, w.beam_max_charge, w.beam_attack_speed_slow * 100.0, w.max_range, w.reload_duration_secs
            ),
        ),
        WeaponKind::FlameBeam => (
            "FLAMETHROWER".to_string(),
            format!(
                "Continuous {:.0} DPS flame ({:.0} fuel) shredding -{:.1} Armor for {:.1}s.\nRange: {:.0}m | Reload: {:.1}s\nBurning targets fuel your Pistol Siphon.",
                w.beam_dps, w.beam_max_charge, w.beam_armor_reduction, w.beam_slow_duration_secs, w.max_range, w.reload_duration_secs
            ),
        ),
        WeaponKind::SpinningBlade => (
            "RAZOR DISC".to_string(),
            format!(
                "Piercing disc slicing through all enemies in a {:.0}m line ({:.0} dmg).\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s\nEmpowered by Razor Momentum pistol stacks.",
                w.max_range, w.damage, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs
            ),
        ),
        WeaponKind::RicochetRail => (
            "RICOCHET RAILGUN".to_string(),
            format!(
                "Bounces up to {} times ({:.0} dmg) and skips water (+{:.0}m range).\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s\nBounced shots snap onto Magnetic Lock targets.",
                w.max_bounces, w.damage, w.water_skip_range_bonus, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs
            ),
        ),
        WeaponKind::FractureBoulder => (
            "FRACTURE BOULDER".to_string(),
            format!(
                "Shatters into {} shrapnel shards ({:.0} dmg) & grants +{:.1} Armor ({:.1}s).\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s | Range: {:.0}m",
                w.shrapnel_count, w.damage, w.on_hit_self_armor_bonus, w.on_hit_self_armor_duration_secs, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs, w.max_range
            ),
        ),
        WeaponKind::DualImpactDart => (
            "BIO-NANO DART".to_string(),
            format!(
                "Damages enemies ({:.0} dmg) OR heals injured allies (+{:.0} HP) on hit.\nMag: {} | Fire Rate: {:.2}s | Reload: {:.1}s | Range: {:.0}m",
                w.damage, w.ally_heal_amount, w.magazine_size, w.fire_rate_secs, w.reload_duration_secs, w.max_range
            ),
        ),
        WeaponKind::Pistol => (
            "STANDARD SIDEARM".to_string(),
            format!("Deals {:.0} dmg up to {:.0}m.", w.damage, w.max_range),
        ),
    }
}

fn describe_custom_pistol_ability(
    h: &moba_shared::HeroDef,
) -> (&'static str, &'static str, &'static str, String, String) {
    let p = &h.pistol;
    let g = &h.level_growth;
    let max_lvl_gain = 24.0_f32;

    if p.on_hit_reveal_duration_secs > 0.0 {
        let lvl25_dur = p.on_hit_reveal_duration_secs + g.pistol_reveal_duration_per_level * max_lvl_gain;
        (
            "TRK",
            "TARGET TRACKER",
            "Reveals enemy through Fog of War on hit",
            format!(
                "Hero hits reveal the target through Fog of War for {:.1}s (blocks stealth).\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_reveal_duration_secs, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: {:.1}s -> {:.1}s Reveal | Cleansable", p.on_hit_reveal_duration_secs, lvl25_dur),
        )
    } else if p.on_hit_vision_steal_per_stack > 0.0 {
        let l1_tot = p.on_hit_vision_steal_per_stack * p.on_hit_vision_steal_max_stacks as f32;
        let l25_per = p.on_hit_vision_steal_per_stack + g.pistol_vision_steal_per_level * max_lvl_gain;
        let l25_tot = l25_per * p.on_hit_vision_steal_max_stacks as f32;
        let l25_dur = p.on_hit_vision_steal_duration_secs + g.pistol_vision_steal_duration_per_level * max_lvl_gain;
        (
            "EYE",
            "FROST VISION STEAL",
            "Steals enemy vision up to x5 stacks",
            format!(
                "Steals {:.1}m vision per hit (up to x{}): shrinks enemy sight & expands yours.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_vision_steal_per_stack, p.on_hit_vision_steal_max_stacks, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: +/-{:.1}m -> +/-{:.1}m | {:.1}s -> {:.1}s", l1_tot, l25_tot, p.on_hit_vision_steal_duration_secs, l25_dur),
        )
    } else if p.on_hit_stamina_drain > 0.0 {
        let l25 = (p.on_hit_stamina_drain + g.pistol_stamina_drain_per_level * max_lvl_gain).min(p.on_hit_stamina_drain_max);
        (
            "STM",
            "STAMINA BREAKER",
            "Burns enemy stamina to trigger Exhausted slow",
            format!(
                "Burns {:.0} enemy stamina per hit, triggering EXHAUSTED slow at 0.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_stamina_drain, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: -{:.0} -> -{:.0} Stamina/Hit (Cap {:.0})", p.on_hit_stamina_drain, l25, p.on_hit_stamina_drain_max),
        )
    } else if p.on_hit_blast_mark_damage_per_stack > 0.0 {
        let l1_tot = p.on_hit_blast_mark_damage_per_stack * p.on_hit_blast_mark_max_stacks as f32;
        let l25_per = (p.on_hit_blast_mark_damage_per_stack + g.pistol_blast_mark_damage_per_level * max_lvl_gain)
            .min(p.on_hit_blast_mark_damage_max_per_stack);
        let l25_tot = l25_per * p.on_hit_blast_mark_max_stacks as f32;
        (
            "BMK",
            "BLAST MARK",
            "Marks target; explosives detonate in AoE",
            format!(
                "Applies up to x{} marks ({:.1}s). Mortar or Explosive Grenade detonates all marks in {:.1}m AoE.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_blast_mark_max_stacks, p.on_hit_blast_mark_duration_secs, p.on_hit_blast_mark_detonate_radius, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: +{:.0} -> +{:.0} Burst (x{}) | AoE {:.1}m", l1_tot, l25_tot, p.on_hit_blast_mark_max_stacks, p.on_hit_blast_mark_detonate_radius),
        )
    } else if p.on_hit_slow_per_stack > 0.0 {
        let l1_tot = (p.on_hit_slow_per_stack * p.on_hit_slow_max_stacks as f32).min(p.on_hit_slow_max_total_ratio) * 100.0;
        let l25_tot = p.on_hit_slow_max_total_ratio * 100.0;
        (
            "VSL",
            "VENOM SLOW",
            "Stacks move speed slow up to x5",
            format!(
                "Each hit stacks -{:.0}% move speed (up to x{}, {:.1}s) to trap enemies in Toxic Pools.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_slow_per_stack * 100.0, p.on_hit_slow_max_stacks, p.on_hit_slow_duration_secs, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: -{:.0}% -> -{:.0}% Max Slow (x{})", l1_tot, l25_tot, p.on_hit_slow_max_stacks),
        )
    } else if p.on_hit_static_bonus_dps_pct_per_stack > 0.0 {
        let l1_b = p.on_hit_static_bonus_dps_pct_per_stack * p.on_hit_static_max_stacks as f32 * 100.0;
        let l25_b = p.on_hit_static_bonus_dps_pct_max_total * 100.0;
        let l25_c = p.on_hit_static_chain_ratio_max_total * 100.0;
        (
            "ARC",
            "STATIC CONDUIT",
            "Marks target for Arc Beam bonus & chain",
            format!(
                "Stacks Static (x{}). Electric Beam gains bonus DPS & chains lightning to {} enemies ({:.1}m).\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_static_max_stacks, p.on_hit_static_chain_max_targets, p.on_hit_static_chain_radius, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: +{:.0}% -> +{:.0}% Beam | Up to {:.0}% Chain", l1_b, l25_b, l25_c),
        )
    } else if p.on_hit_cauterize_per_stack > 0.0 {
        let l1_ah = p.on_hit_cauterize_per_stack * p.on_hit_cauterize_max_stacks as f32 * 100.0;
        let l25_ah = p.on_hit_cauterize_max_total_ratio * 100.0;
        (
            "CAT",
            "CAUTERIZE & SIPHON",
            "Stacks Anti-Heal & siphons Flame fuel",
            format!(
                "Stacks Anti-Heal (x{}) and siphons +{:.0} FlameBeam fuel when hitting burning enemies.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_cauterize_max_stacks, p.on_hit_burning_fuel_siphon, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: -{:.0}% -> -{:.0}% Heal | +{:.0}->{:.0} Fuel", l1_ah, l25_ah, p.on_hit_burning_fuel_siphon, p.on_hit_burning_fuel_siphon_max),
        )
    } else if p.on_hit_momentum_move_speed_pct_per_stack > 0.0 {
        let l1_s = p.on_hit_momentum_move_speed_pct_per_stack * p.on_hit_momentum_max_stacks as f32 * 100.0;
        let l25_s = p.on_hit_momentum_move_speed_pct_max_total * 100.0;
        let l25_d = p.on_hit_momentum_primary_dmg_pct_max_total * 100.0;
        (
            "RSH",
            "RAZOR MOMENTUM",
            "Stacks self Move Speed & Blade Damage",
            format!(
                "Hero hits stack self Move Speed & Primary Blade Damage (x{}, {:.1}s).\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_momentum_max_stacks, p.on_hit_momentum_duration_secs, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: +{:.0}% -> +{:.0}% Speed | Up to +{:.0}% Blade", l1_s, l25_s, l25_d),
        )
    } else if p.on_hit_magnetic_bounce_dmg_pct_per_stack > 0.0 {
        let l1_b = p.on_hit_magnetic_bounce_dmg_pct_per_stack * p.on_hit_magnetic_max_stacks as f32 * 100.0;
        let l25_b = p.on_hit_magnetic_bounce_dmg_pct_max_total * 100.0;
        (
            "MAG",
            "MAGNETIC LOCK",
            "Bounced Rail shots home in for bonus dmg",
            format!(
                "Marks enemy (x{}). Bounced RicochetRail shots snap within {:.0}m with bonus damage.\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_magnetic_max_stacks, p.on_hit_magnetic_seek_radius, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: +{:.0}% -> +{:.0}% Bounce Dmg | Seek {:.0}m", l1_b, l25_b, p.on_hit_magnetic_seek_radius),
        )
    } else if p.on_hit_tremor_dmg_reduction_per_stack > 0.0 {
        let l1_r = p.on_hit_tremor_dmg_reduction_per_stack * p.on_hit_tremor_max_stacks as f32 * 100.0;
        let l25_r = p.on_hit_tremor_dmg_reduction_max_total * 100.0;
        (
            "TRM",
            "CONCUSSIVE TREMOR",
            "Weakens enemy Outgoing Damage up to x5",
            format!(
                "Heavy rounds weaken enemy Outgoing Damage per hit (up to x{}, {:.1}s).\nBase Pistol: {:.0} dmg | Mag {} | {:.2}s ROF | {:.0}m range",
                p.on_hit_tremor_max_stacks, p.on_hit_tremor_duration_secs, p.damage, p.magazine_size, p.fire_rate_secs, p.max_range
            ),
            format!("Lvl 1 -> 25: -{:.0}% -> -{:.0}% Enemy Outgoing Dmg", l1_r, l25_r),
        )
    } else if p.on_hit_triage_cooldown_secs > 0.0 {
        (
            "TRG",
            "TRIAGE CLEANSE",
            "Skill shot: cleanses & heals ally on hit",
            format!(
                "Shoot an injured/debuffed ally to CLEANSE all debuffs, heal +{:.0} HP & restore +{:.0} Stamina. Passes through healthy allies. Enemy hits refund -{:.1}s CD.\nBase Pistol: {:.0} dmg | Mag {} | {:.0}m range",
                p.on_hit_triage_heal, p.on_hit_triage_stamina_restore, p.on_hit_triage_enemy_cd_refund_secs, p.damage, p.magazine_size, p.max_range
            ),
            format!(
                "Lvl 1 -> 25: +{:.0}->{:.0} HP | +{:.0}->{:.0} Stm | {:.1}s->{:.1}s CD",
                p.on_hit_triage_heal, p.on_hit_triage_heal_max,
                p.on_hit_triage_stamina_restore, p.on_hit_triage_stamina_restore_max,
                p.on_hit_triage_cooldown_secs, p.on_hit_triage_cooldown_min_secs
            ),
        )
    } else {
        (
            "PST",
            "TACTICAL SIDEARM",
            "Fast backup sidearm",
            format!("Deals {:.0} dmg up to {:.0}m. Mag {} | Rel {:.1}s", p.damage, p.max_range, p.magazine_size, p.reload_duration_secs),
            format!("Fire Rate {:.2}s | Range {:.0}m", p.fire_rate_secs, p.max_range),
        )
    }
}

fn update_hero_select_tooltip_system(
    match_flow: Res<ClientMatchFlow>,
    triggers_q: Query<(&Hovered, &HeroSelectTooltipTrigger)>,
    mut popup_q: Query<(&mut Node, &mut BorderColor), With<HeroSelectTooltipPopup>>,
    mut title_q: Query<&mut Text, (With<HeroSelectTooltipTitle>, Without<HeroSelectTooltipSub>, Without<HeroSelectTooltipBody>)>,
    mut sub_q: Query<(&mut Text, &mut TextColor), (With<HeroSelectTooltipSub>, Without<HeroSelectTooltipTitle>, Without<HeroSelectTooltipBody>)>,
    mut body_q: Query<&mut Text, (With<HeroSelectTooltipBody>, Without<HeroSelectTooltipTitle>, Without<HeroSelectTooltipSub>)>,
) {
    let Ok((mut pop_node, mut pop_border)) = popup_q.single_mut() else {
        return;
    };
    if match_flow.current_phase() != MatchPhase::HeroSelect {
        if pop_node.display != Display::None {
            pop_node.display = Display::None;
        }
        return;
    }
    let hovered_trigger = triggers_q.iter().find(|(h, _)| h.get()).map(|(_, t)| t);
    if let Some(trig) = hovered_trigger {
        if pop_node.display != Display::Flex {
            pop_node.display = Display::Flex;
        }
        *pop_border = BorderColor::all(trig.accent);
        if let Ok(mut t) = title_q.single_mut() {
            if **t != trig.title { **t = trig.title.clone(); }
        }
        if let Ok((mut s, mut sc)) = sub_q.single_mut() {
            if **s != trig.subtitle { **s = trig.subtitle.clone(); }
            *sc = TextColor(trig.accent);
        }
        if let Ok(mut b) = body_q.single_mut() {
            if **b != trig.body { **b = trig.body.clone(); }
        }
    } else if pop_node.display != Display::None {
        pop_node.display = Display::None;
    }
}

#[allow(clippy::too_many_arguments)]
fn update_weapon_showcase_studio_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut studio: ResMut<WeaponShowcaseStudio>,
    mut cam_q: Query<(&WeaponShowcaseCamera, &mut Camera)>,
    mut model_q: Query<(Entity, &WeaponShowcaseModelRoot, &mut Transform)>,
) {
    const PRIMARY_STAGE: Vec3 = Vec3::new(-600.0, 200.0, -600.0);
    const PISTOL_STAGE: Vec3 = Vec3::new(-640.0, 200.0, -600.0);

    if !studio.initialized {
        let make_rt_image = |imgs: &mut Assets<Image>| -> Handle<Image> {
            let size = Extent3d {
                width: 320,
                height: 180,
                depth_or_array_layers: 1,
            };
            let mut img = Image::new_fill(
                size,
                TextureDimension::D2,
                &[10, 16, 26, 255],
                TextureFormat::Bgra8UnormSrgb,
                RenderAssetUsages::default(),
            );
            img.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::RENDER_ATTACHMENT;
            imgs.add(img)
        };
        studio.primary_image = make_rt_image(&mut images);
        studio.pistol_image = make_rt_image(&mut images);
        studio.initialized = true;

        for (is_pistol, stage, img_h, order, ring_col) in [
            (false, PRIMARY_STAGE, studio.primary_image.clone(), -2, Color::srgb(0.42, 0.56, 0.68)),
            (true, PISTOL_STAGE, studio.pistol_image.clone(), -3, Color::srgb(0.76, 0.62, 0.34)),
        ] {
            let cam_pos = stage + Vec3::new(0.0, 0.34, 1.65);
            commands.spawn((
                WeaponShowcaseCamera { is_pistol },
                Camera3d::default(),
                Camera {
                    order,
                    is_active: false,
                    clear_color: ClearColorConfig::Custom(Color::srgba(0.03, 0.05, 0.10, 1.0)),
                    ..default()
                },
                RenderTarget::Image(img_h.into()),
                AmbientLight {
                    color: Color::srgb(0.86, 0.92, 1.0),
                    brightness: 950.0,
                    ..default()
                },
                Transform::from_translation(cam_pos).looking_at(stage + Vec3::new(0.0, 0.06, 0.0), Vec3::Y),
            ));
            commands.spawn((
                PointLight {
                    color: Color::srgb(0.95, 0.97, 1.0),
                    intensity: 45_000.0,
                    range: 12.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(stage + Vec3::new(1.5, 1.6, 1.8)),
            ));
            commands.spawn((
                PointLight {
                    color: ring_col,
                    intensity: 28_000.0,
                    range: 10.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(stage + Vec3::new(-1.4, 0.8, -1.2)),
            ));
            commands.spawn((
                Mesh3d(meshes.add(Torus::new(0.56, 0.59))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: ring_col,
                    emissive: LinearRgba::from(ring_col) * 2.2,
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(stage + Vec3::new(0.0, -0.34, 0.0)),
            ));
        }
    }

    let in_hero_select = match_flow.snapshot.as_ref().map(|s| s.phase) == Some(MatchPhase::HeroSelect);
    for (_, mut cam) in &mut cam_q {
        cam.is_active = in_hero_select;
    }

    if !in_hero_select {
        if studio.spawned_hero_index.is_some() {
            for (ent, _, _) in &model_q {
                safe_despawn(&mut commands, ent);
            }
            studio.spawned_hero_index = None;
        }
        return;
    }

    if studio.spawned_hero_index != Some(match_flow.preview_hero_index) {
        for (ent, _, _) in &model_q {
            safe_despawn(&mut commands, ent);
        }
        let hero = config.active_hero(match_flow.preview_hero_index);
        for (is_pistol, stage, w_def, base_scale) in [
            (false, PRIMARY_STAGE, &hero.weapon_models.primary, 0.95_f32),
            (true, PISTOL_STAGE, &hero.weapon_models.pistol, 1.25_f32),
        ] {
            if !custom_glb_exists(&w_def.model_path) {
                continue;
            }
            let scene_h = asset_server.load(format!("{}#Scene0", w_def.model_path));
            let s = (w_def.model_transform.scale.0.abs()
                .max(w_def.model_transform.scale.1.abs())
                .max(w_def.model_transform.scale.2.abs()))
                .clamp(0.05, 5.0)
                * base_scale;
            commands
                .spawn((
                    WeaponShowcaseModelRoot {
                        is_pistol,
                        base_pos: stage + Vec3::new(0.0, 0.04, 0.0),
                    },
                    Transform::from_translation(stage + Vec3::new(0.0, 0.04, 0.0)),
                    Visibility::Visible,
                ))
                .with_children(|parent| {
                    parent.spawn((
                        WorldAssetRoot(scene_h),
                        Transform::from_scale(Vec3::splat(s))
                            .with_rotation(Quat::from_rotation_x(0.10)),
                        Visibility::Inherited,
                    ));
                });
        }
        studio.spawned_hero_index = Some(match_flow.preview_hero_index);
    }

    studio.yaw_rad += 0.85 * time.delta_secs();
    let bob = (time.elapsed_secs() * 2.2).sin() * 0.025;
    for (_, root, mut tf) in &mut model_q {
        let phase_off = if root.is_pistol { 1.1 } else { 0.0 };
        tf.rotation = Quat::from_rotation_y(studio.yaw_rad + phase_off);
        tf.translation = root.base_pos + Vec3::new(0.0, bob, 0.0);
    }
}

#[allow(deprecated)]
#[derive(SystemParam)]
struct MatchOverlayUiQueries<'w, 's> {
    overlay_q: Query<'w, 's, (&'static mut Node, &'static mut BackgroundColor), With<MatchOverlayRoot>>,
    badge_q: Query<'w, 's, &'static mut Text, With<MatchPhaseBadgeText>>,
    header_q: Query<'w, 's, &'static mut Text, (With<MatchPhaseHeaderText>, Without<MatchPhaseBadgeText>)>,
    turn_q: Query<'w, 's, (&'static mut Text, &'static mut TextColor), (With<MatchTurnBannerText>, Without<MatchPhaseHeaderText>, Without<MatchPhaseBadgeText>)>,
    timer_q: Query<'w, 's, &'static mut Text, (With<MatchTimerText>, Without<MatchTurnBannerText>, Without<MatchPhaseHeaderText>, Without<MatchPhaseBadgeText>)>,
    timer_fill_q: Query<'w, 's, (&'static mut Node, &'static mut BackgroundColor), (With<MatchTimerFillBar>, Without<MatchOverlayRoot>)>,
    bottom_fill_q: Query<'w, 's, &'static mut Node, (With<MatchBottomBarFill>, Without<MatchTimerFillBar>, Without<MatchOverlayRoot>)>,
    bottom_txt_q: Query<'w, 's, &'static mut Text, (With<MatchBottomStatusText>, Without<MatchTimerText>, Without<MatchTurnBannerText>, Without<MatchPhaseHeaderText>, Without<MatchPhaseBadgeText>)>,
    dyn_root_q: Query<'w, 's, (Entity, &'static mut Node), (With<MatchDynamicContentRoot>, Without<MatchOverlayRoot>, Without<MatchTimerFillBar>, Without<MatchBottomBarFill>)>,
    hs_root_q: Query<'w, 's, &'static mut Node, (With<HeroSelectWorkspaceRoot>, Without<MatchDynamicContentRoot>, Without<MatchOverlayRoot>, Without<MatchTimerFillBar>, Without<MatchBottomBarFill>)>,
    specs_root_q: Query<'w, 's, Entity, With<HeroSpecsPanelRoot>>,
    draft_strip_q: Query<'w, 's, Entity, With<DraftStripRoot>>,
    hero_btn_q: Query<'w, 's, (&'static Hovered, &'static HeroPickButton, &'static mut BackgroundColor, &'static mut BorderColor), (Without<MatchOverlayRoot>, Without<HeroLockInButton>, Without<MatchTimerFillBar>)>,
    hero_badge_q: Query<'w, 's, (&'static HeroPickStatusBadge, &'static mut Text, &'static mut TextColor), (Without<MatchPhaseBadgeText>, Without<MatchPhaseHeaderText>, Without<MatchTurnBannerText>, Without<MatchTimerText>, Without<MatchBottomStatusText>)>,
    lock_btn_q: Query<'w, 's, (&'static Hovered, &'static mut BackgroundColor, &'static mut BorderColor), (With<HeroLockInButton>, Without<MatchOverlayRoot>, Without<MatchTimerFillBar>)>,
    lock_txt_q: Query<'w, 's, &'static mut Text, (With<HeroLockInButtonText>, Without<HeroPickStatusBadge>, Without<MatchPhaseBadgeText>, Without<MatchPhaseHeaderText>, Without<MatchTurnBannerText>, Without<MatchTimerText>, Without<MatchBottomStatusText>)>,
    pulse_dots_q: Query<'w, 's, (&'static PulseAnimatedDot, &'static mut BackgroundColor), (Without<MatchOverlayRoot>, Without<HeroLockInButton>, Without<HeroPickButton>, Without<MatchTimerFillBar>)>,
    children_q: Query<'w, 's, &'static Children>,
}

fn despawn_children_of(commands: &mut Commands, parent: Entity, children_q: &Query<&Children>) {
    if let Ok(children) = children_q.get(parent) {
        for child in children.iter() {
            safe_despawn(&mut *commands, child);
        }
    }
}

fn match_overlay_ui_system(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    config: Res<GameConfig>,
    studio: Res<WeaponShowcaseStudio>,
    mut net: ResMut<ClientNetwork>,
    mut match_flow: ResMut<ClientMatchFlow>,
    mut ui: MatchOverlayUiQueries,
    mut audio_ctx: ResMut<AudioFrameContext>,
    mut audio_q: ResMut<AudioEventQueue>,
    mut last_rebuild_key: Local<String>,
    mut prev_picked_heroes: Local<Vec<Option<String>>>,
) {
    let phase = match_flow.current_phase();
    audio_ctx.in_hero_select = phase == MatchPhase::HeroSelect;
    let now = time.elapsed_secs();

    if let Ok((mut root_node, mut root_bg)) = ui.overlay_q.single_mut() {
        if phase == MatchPhase::InGame {
            if root_node.display != Display::None {
                root_node.display = Display::None;
            }
            return;
        }
        if root_node.display != Display::Flex {
            root_node.display = Display::Flex;
        }
        let target_bg = match phase {
            MatchPhase::HeroSelect => Color::srgba(0.02, 0.04, 0.07, config.hero_select_preview.backdrop_alpha),
            MatchPhase::BattleLoading => Color::srgba(0.02, 0.04, 0.07, 0.28),
            _ => Color::srgba(0.03, 0.05, 0.08, 0.94),
        };
        if root_bg.0 != target_bg {
            *root_bg = BackgroundColor(target_bg);
        }
    }

    if let Ok((_, mut dyn_node)) = ui.dyn_root_q.single_mut() {
        let want = if phase == MatchPhase::HeroSelect { Display::None } else { Display::Flex };
        if dyn_node.display != want {
            dyn_node.display = want;
        }
    }
    if let Ok(mut hs_node) = ui.hs_root_q.single_mut() {
        let want = if phase == MatchPhase::HeroSelect { Display::Flex } else { Display::None };
        if hs_node.display != want {
            hs_node.display = want;
        }
    }

    for (dot, mut bg) in &mut ui.pulse_dots_q {
        let pulse = 0.45 + 0.55 * ((now * 4.5 + dot.phase_offset).sin() * 0.5 + 0.5);
        let c = bg.0;
        *bg = BackgroundColor(c.with_alpha(pulse));
    }

    let taken_ids: HashSet<String> = match_flow
        .snapshot
        .as_ref()
        .map(|s| s.taken_hero_ids.iter().cloned().collect())
        .unwrap_or_default();
    let is_my_turn = match_flow
        .snapshot
        .as_ref()
        .is_some_and(|s| s.current_pick_slot == match_flow.your_slot);

    let left_just_pressed = mouse.just_pressed(MouseButton::Left);

    for (hovered, btn, mut bg, mut border) in &mut ui.hero_btn_q {
        let hero = config.active_hero(btn.hero_index);
        let is_taken = taken_ids.contains(&hero.id);

        if phase == MatchPhase::HeroSelect && hovered.get() && left_just_pressed {
            match_flow.preview_hero_index = btn.hero_index;
        }
        let is_selected = btn.hero_index == match_flow.preview_hero_index;

        let (target_bg, target_border) = if is_selected {
            (
                Color::srgba(0.14, 0.30, 0.48, 0.96),
                Color::srgb(0.98, 0.82, 0.28),
            )
        } else if is_taken {
            (
                Color::srgba(0.10, 0.08, 0.10, 0.65),
                Color::srgba(0.55, 0.25, 0.28, 0.55),
            )
        } else if hovered.get() {
            (
                Color::srgba(0.12, 0.22, 0.34, 0.94),
                Color::srgb(0.45, 0.82, 0.98),
            )
        } else {
            (
                Color::srgba(0.07, 0.11, 0.17, 0.90),
                Color::srgba(0.24, 0.38, 0.54, 0.60),
            )
        };
        *bg = BackgroundColor(target_bg);
        *border = BorderColor::all(target_border);
    }

    for (badge, mut txt, mut col) in &mut ui.hero_badge_q {
        let hero = config.active_hero(badge.hero_index);
        let is_taken = taken_ids.contains(&hero.id);
        let is_sel = badge.hero_index == match_flow.preview_hero_index;
        let (label, c) = if is_taken {
            ("TAKEN", Color::srgb(0.95, 0.38, 0.38))
        } else if is_sel {
            ("VIEWING", Color::srgb(0.98, 0.84, 0.32))
        } else {
            ("READY", Color::srgb(0.32, 0.88, 0.64))
        };
        if **txt != label {
            **txt = label.to_string();
        }
        *col = TextColor(c);
    }

    let preview_hero = config.active_hero(match_flow.preview_hero_index);
    let preview_taken = taken_ids.contains(&preview_hero.id);
    if let Ok((hovered, mut bg, mut border)) = ui.lock_btn_q.single_mut() {
        let can_lock = phase == MatchPhase::HeroSelect && is_my_turn && !preview_taken;
        if hovered.get() && left_just_pressed && can_lock {
            if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::SelectHero {
                hero_id: preview_hero.id.clone(),
            }) {
                net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
            }
        }
        let (b_bg, b_bd) = if !can_lock {
            (Color::srgba(0.16, 0.18, 0.22, 0.80), Color::srgba(0.40, 0.44, 0.50, 0.55))
        } else if hovered.get() {
            (Color::srgb(0.16, 0.62, 0.38), Color::srgb(0.45, 1.0, 0.72))
        } else {
            (Color::srgb(0.10, 0.48, 0.30), Color::srgb(0.24, 0.92, 0.58))
        };
        *bg = BackgroundColor(b_bg);
        *border = BorderColor::all(b_bd);

        if let Ok(mut ltxt) = ui.lock_txt_q.single_mut() {
            let next_lbl = if preview_taken {
                "HERO ALREADY TAKEN"
            } else if !is_my_turn {
                "WAIT FOR YOUR TURN"
            } else {
                "LOCK IN HERO"
            };
            if **ltxt != next_lbl {
                **ltxt = next_lbl.to_string();
            }
        }
    }

    let Some(snap) = &match_flow.snapshot else {
        return;
    };
    if phase == MatchPhase::HeroSelect {
        if prev_picked_heroes.len() != snap.players.len() {
            *prev_picked_heroes = snap.players.iter().map(|pl| pl.selected_hero_id.clone()).collect();
        } else {
            for (idx, pl) in snap.players.iter().enumerate() {
                if prev_picked_heroes[idx].is_none() && pl.selected_hero_id.is_some() {
                    audio_q.0.push(ClientAudioEvent::HeroSelected);
                }
                prev_picked_heroes[idx] = pl.selected_hero_id.clone();
            }
        }
    } else if !prev_picked_heroes.is_empty() {
        prev_picked_heroes.clear();
    }

    if let Ok(mut b) = ui.badge_q.single_mut() {
        let s = match snap.phase {
            MatchPhase::WaitingForPlayers => "PHASE 1 / 3  •  LOBBY",
            MatchPhase::HeroSelect => "PHASE 2 / 3  •  DRAFT",
            MatchPhase::BattleLoading => "PHASE 3 / 3  •  VERSUS",
            MatchPhase::InGame => "",
        };
        if **b != s { **b = s.to_string(); }
    }
    if let Ok(mut h) = ui.header_q.single_mut() {
        let s = match snap.phase {
            MatchPhase::WaitingForPlayers => format!("ASSEMBLING SQUADS  ({} / {})", snap.connected_count, snap.required_players),
            MatchPhase::HeroSelect => "CHOOSE YOUR OPERATIVE".to_string(),
            MatchPhase::BattleLoading => "BATTLE IMMINENT  •  DAWN vs DUSK".to_string(),
            MatchPhase::InGame => String::new(),
        };
        if **h != s { **h = s; }
    }
    if let Ok((mut t_txt, mut t_col)) = ui.turn_q.single_mut() {
        let (s, c) = match snap.phase {
            MatchPhase::WaitingForPlayers => (
                format!("{} SLOTS OPEN", snap.required_players.saturating_sub(snap.connected_count)),
                Color::srgb(0.95, 0.78, 0.32),
            ),
            MatchPhase::HeroSelect => {
                if is_my_turn {
                    ("YOUR TURN TO PICK!".to_string(), Color::srgb(0.32, 0.96, 0.62))
                } else if let Some(slot) = snap.current_pick_slot {
                    (format!("SLOT {} PICKING...", slot + 1), Color::srgb(0.95, 0.78, 0.32))
                } else {
                    ("DRAFT COMPLETE".to_string(), Color::srgb(0.45, 0.88, 1.0))
                }
            }
            MatchPhase::BattleLoading => {
                let loaded_cnt = snap.players.iter().filter(|p| p.map_loaded).count();
                (format!("DEPLOYING {}/{}", loaded_cnt, snap.players.len()), Color::srgb(0.45, 0.92, 1.0))
            }
            MatchPhase::InGame => (String::new(), Color::WHITE),
        };
        if **t_txt != s { **t_txt = s; }
        *t_col = TextColor(c);
    }

    let (timer_label, timer_ratio, timer_col, bottom_ratio, bottom_label) = match snap.phase {
        MatchPhase::WaitingForPlayers => {
            let r = (snap.connected_count as f32) / (snap.required_players.max(1) as f32);
            (
                format!("{}/{}", snap.connected_count, snap.required_players),
                r,
                Color::srgb(0.28, 0.86, 0.65),
                r,
                format!("Waiting for players to connect... ({} / {} ready)", snap.connected_count, snap.required_players),
            )
        }
        MatchPhase::HeroSelect => {
            let max_t = moba_shared::HERO_PICK_TIME_SECS.max(1.0);
            let r = (snap.pick_time_remaining / max_t).clamp(0.0, 1.0);
            let col = if snap.pick_time_remaining <= 8.0 {
                Color::srgb(0.98, 0.32, 0.32)
            } else {
                Color::srgb(0.26, 0.86, 0.98)
            };
            let draft_prog = (snap.current_draft_step as f32) / (snap.draft_order.len().max(1) as f32);
            (
                format!("{:.0}s", snap.pick_time_remaining.max(0.0)),
                r,
                col,
                draft_prog,
                format!("Draft Step {} of {}  •  3D Armory Preview", (snap.current_draft_step + 1).min(snap.draft_order.len().max(1)), snap.draft_order.len().max(1)),
            )
        }
        MatchPhase::BattleLoading => {
            let loaded_cnt = snap.players.iter().filter(|p| p.map_loaded).count();
            let r = (loaded_cnt as f32) / (snap.players.len().max(1) as f32);
            (
                format!("{:.0}%", r * 100.0),
                r,
                Color::srgb(0.32, 0.95, 0.68),
                r,
                "Synchronizing 3D Arena & Hero Assets...".to_string(),
            )
        }
        MatchPhase::InGame => (String::new(), 1.0, Color::WHITE, 1.0, String::new()),
    };

    if let Ok(mut tm) = ui.timer_q.single_mut() {
        if **tm != timer_label { **tm = timer_label; }
    }
    if let Ok((mut tf_node, mut tf_bg)) = ui.timer_fill_q.single_mut() {
        tf_node.width = percent(timer_ratio * 100.0);
        *tf_bg = BackgroundColor(timer_col);
    }
    if let Ok(mut bf_node) = ui.bottom_fill_q.single_mut() {
        bf_node.width = percent(bottom_ratio * 100.0);
    }
    if let Ok(mut bt) = ui.bottom_txt_q.single_mut() {
        if **bt != bottom_label { **bt = bottom_label; }
    }

    let players_sig: String = snap
        .players
        .iter()
        .map(|p| format!("{}:{}:{}:{}", p.slot_index, p.connected as u8, p.selected_hero_id.as_deref().unwrap_or(""), p.map_loaded as u8))
        .collect::<Vec<_>>()
        .join(",");
    let rebuild_key = format!(
        "{:?}|{}|{}|{}|{}",
        snap.phase,
        match_flow.preview_hero_index,
        snap.current_draft_step,
        snap.current_pick_slot.map_or(99, |s| s),
        players_sig
    );
    if *last_rebuild_key == rebuild_key {
        return;
    }
    *last_rebuild_key = rebuild_key;

    match snap.phase {
        MatchPhase::WaitingForPlayers => {
            if let Ok((dyn_ent, _)) = ui.dyn_root_q.single_mut() {
                despawn_children_of(&mut commands, dyn_ent, &ui.children_q);
                commands.entity(dyn_ent).with_children(|center| {
                    center.spawn(Node {
                        width: percent(90),
                        max_width: px(980.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(28.0),
                        ..default()
                    })
                    .with_children(|cols| {
                        for (team_id, title, team_col) in [
                            (TeamId::Dawn, "TEAM DAWN", Color::srgb(0.18, 0.90, 0.62)),
                            (TeamId::Dusk, "TEAM DUSK", Color::srgb(0.95, 0.34, 0.34)),
                        ] {
                            cols.spawn((
                                Node {
                                    width: percent(48),
                                    padding: UiRect::all(px(16.0)),
                                    border: UiRect::all(px(1.5)),
                                    border_radius: BorderRadius::all(px(12.0)),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(10.0),
                                    ..default()
                                },
                                BorderColor::all(team_col.with_alpha(0.55)),
                                BackgroundColor(Color::srgba(0.05, 0.08, 0.13, 0.92)),
                            ))
                            .with_children(|panel| {
                                panel.spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: px(8.0),
                                    ..default()
                                })
                                .with_children(|th| {
                                    th.spawn((
                                        Node {
                                            width: px(12.0),
                                            height: px(12.0),
                                            border_radius: BorderRadius::all(px(6.0)),
                                            ..default()
                                        },
                                        BackgroundColor(team_col),
                                    ));
                                    th.spawn((
                                        Text::new(title),
                                        TextFont { font_size: FontSize::Px(17.0), ..default() },
                                        TextColor(team_col),
                                    ));
                                });

                                for p in snap.players.iter().filter(|pl| pl.team == team_id) {
                                    let is_me = Some(p.slot_index) == match_flow.your_slot;
                                    let card_col = if p.connected {
                                        Color::srgb(0.20, 0.92, 0.60)
                                    } else {
                                        Color::srgb(0.95, 0.72, 0.28)
                                    };
                                    panel.spawn((
                                        Node {
                                            width: percent(100),
                                            padding: UiRect::axes(px(12.0), px(10.0)),
                                            border: UiRect::all(px(1.2)),
                                            border_radius: BorderRadius::all(px(8.0)),
                                            flex_direction: FlexDirection::Row,
                                            justify_content: JustifyContent::SpaceBetween,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        BorderColor::all(if is_me { Color::srgb(0.35, 0.90, 1.0) } else { card_col.with_alpha(0.45) }),
                                        BackgroundColor(if p.connected { Color::srgba(0.08, 0.18, 0.15, 0.85) } else { Color::srgba(0.08, 0.10, 0.15, 0.75) }),
                                    ))
                                    .with_children(|card| {
                                        card.spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Center,
                                            column_gap: px(10.0),
                                            ..default()
                                        })
                                        .with_children(|left| {
                                            if p.connected {
                                                left.spawn((
                                                    Node {
                                                        width: px(14.0),
                                                        height: px(14.0),
                                                        border_radius: BorderRadius::all(px(7.0)),
                                                        ..default()
                                                    },
                                                    BackgroundColor(card_col),
                                                ));
                                            } else {
                                                left.spawn((
                                                    PulseAnimatedDot { phase_offset: p.slot_index as f32 * 0.9 },
                                                    Node {
                                                        width: px(14.0),
                                                        height: px(14.0),
                                                        border_radius: BorderRadius::all(px(7.0)),
                                                        ..default()
                                                    },
                                                    BackgroundColor(card_col),
                                                ));
                                            }
                                            left.spawn((
                                                Text::new(if p.connected {
                                                    format!("SLOT {}  •  ID {}", p.slot_index + 1, p.client_id.unwrap_or(0))
                                                } else {
                                                    format!("SLOT {}  •  Awaiting Operative...", p.slot_index + 1)
                                                }),
                                                TextFont { font_size: FontSize::Px(13.5), ..default() },
                                                TextColor(if p.connected { Color::WHITE } else { Color::srgb(0.68, 0.74, 0.82) }),
                                            ));
                                        });

                                        card.spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Center,
                                            column_gap: px(6.0),
                                            ..default()
                                        })
                                        .with_children(|right| {
                                            if is_me {
                                                right.spawn((
                                                    Node {
                                                        padding: UiRect::axes(px(7.0), px(2.0)),
                                                        border_radius: BorderRadius::all(px(4.0)),
                                                        ..default()
                                                    },
                                                    BackgroundColor(Color::srgba(0.20, 0.78, 0.98, 0.25)),
                                                ))
                                                .with_children(|yb| {
                                                    yb.spawn((
                                                        Text::new("YOU"),
                                                        TextFont { font_size: FontSize::Px(10.5), ..default() },
                                                        TextColor(Color::srgb(0.45, 0.94, 1.0)),
                                                    ));
                                                });
                                            }
                                            right.spawn((
                                                Text::new(if p.connected { "JOINED" } else { "WAITING" }),
                                                TextFont { font_size: FontSize::Px(11.5), ..default() },
                                                TextColor(card_col),
                                            ));
                                        });
                                    });
                                }
                            });
                        }
                    });
                });
            }
        }
        MatchPhase::HeroSelect => {
            if let Ok(specs_ent) = ui.specs_root_q.single() {
                despawn_children_of(&mut commands, specs_ent, &ui.children_q);
                let h = config.active_hero(match_flow.preview_hero_index);
                let (pri_title, pri_full_desc) = describe_primary_weapon_mechanic(h);
                let (pst_badge, pst_title, pst_short, pst_full_desc, pst_scale_txt) = describe_custom_pistol_ability(h);

                let slate_card = Color::srgba(0.085, 0.112, 0.145, 0.94);
                let slate_border = Color::srgba(0.22, 0.28, 0.36, 0.85);
                let text_white = Color::srgb(0.93, 0.95, 0.97);
                let text_muted = Color::srgb(0.56, 0.63, 0.70);
                let accent_gold = Color::srgb(0.80, 0.66, 0.36);
                let accent_steel = Color::srgb(0.54, 0.70, 0.84);
                let accent_green = Color::srgb(0.22, 0.50, 0.25);
                let accent_blue = Color::srgb(0.16, 0.40, 0.62);

                let pri_dmg_short = if h.weapon.beam_dps > 0.0 {
                    format!("{:.0} DPS", h.weapon.beam_dps)
                } else if h.weapon.pellets_per_shot > 1 {
                    format!("{:.0}x{}", h.weapon.damage, h.weapon.pellets_per_shot)
                } else {
                    format!("{:.0}", h.weapon.damage)
                };

                let grn_desc = match h.grenade.kind {
                    GrenadeKind::Explosive => format!("Deals {:.0} AoE damage ({:.1}m radius). Detonates Blast Marks.", h.grenade.damage, h.grenade.aoe_radius),
                    GrenadeKind::Smoke => format!("Creates a {:.1}m Fog of War smoke cloud for {:.1}s.", h.grenade.aoe_radius, h.grenade.effect_duration_secs),
                    GrenadeKind::Sonic => format!("Reduces enemy vision by {:.0}% & mutes audio for {:.1}s ({:.1}m AoE).", h.grenade.effect_strength * 100.0, h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::Fire => format!("Burns ground for {:.0} DPS over {:.1}s ({:.1}m AoE).", h.grenade.effect_strength, h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::Slow => format!("Slows enemies by -{:.0}% for {:.1}s ({:.1}m AoE).", h.grenade.effect_strength * 100.0, h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::StaminaDrain => format!("Drains enemy stamina to 0 for {:.1}s ({:.1}m AoE).", h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::Disarm => format!("Disarms enemies (blocks firing) for {:.1}s ({:.1}m AoE).", h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::Vision => format!("Grants {:.1}m team vision for {:.1}s.", h.grenade.aoe_radius, h.grenade.effect_duration_secs),
                    GrenadeKind::GravityVortex => format!("Pulls enemies inward at {:.1}m/s for {:.1}s ({:.1}m AoE).", h.grenade.effect_strength, h.grenade.effect_duration_secs, h.grenade.aoe_radius),
                    GrenadeKind::TectonicWall => format!("Raises a {:.0} HP stone barrier ({:.1}m wide) for {:.1}s.", h.grenade.effect_strength, h.grenade.aoe_radius * 2.0, h.grenade.effect_duration_secs),
                    GrenadeKind::BioNano => format!("Heals allies +{:.0} HP/s & applies -{:.0}% Anti-Heal to foes for {:.1}s.", h.grenade.effect_strength, h.grenade.secondary_effect_strength * 100.0, h.grenade.effect_duration_secs),
                };

                let env_tooltip_body = format!(
                    "Vision: {:.0}m Day / {:.0}m Night (+{:.0}m High Ground)\nDAY: {}\nNIGHT: {}\nCLEAR: {}\nRAINY: {}\nSNOWY: {}",
                    h.vision_range,
                    h.night_vision_range,
                    h.high_ground_vision_bonus,
                    format_env_modifier_compact(&h.environment.day),
                    format_env_modifier_compact(&h.environment.night),
                    format_env_modifier_compact(&h.environment.clear),
                    format_env_modifier_compact(&h.environment.rainy),
                    format_env_modifier_compact(&h.environment.snowy),
                );

                commands.entity(specs_ent).with_children(|sp| {
                    // 1. Clean Hero Header
                    sp.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(3.0),
                        ..default()
                    })
                    .with_children(|hdr| {
                        hdr.spawn((
                            Text::new(h.display_name.to_uppercase()),
                            TextFont { font_size: FontSize::Px(22.0), ..default() },
                            TextColor(text_white),
                        ));
                        hdr.spawn((
                            Text::new(hero_archetype_label(h.weapon.weapon_kind)),
                            TextFont { font_size: FontSize::Px(11.5), ..default() },
                            TextColor(text_muted),
                        ));
                    });

                    // 2. Dota-Style Compact Stat Row + Health / Stamina Bars
                    sp.spawn((
                        Node {
                            width: percent(100),
                            padding: UiRect::all(px(10.0)),
                            border: UiRect::all(px(1.0)),
                            border_radius: BorderRadius::all(px(5.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(8.0),
                            ..default()
                        },
                        BorderColor::all(slate_border),
                        BackgroundColor(slate_card),
                    ))
                    .with_children(|stats| {
                        stats.spawn(Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        })
                        .with_children(|row| {
                            for (lbl, val) in [
                                ("DMG", pri_dmg_short.clone()),
                                ("ARMOR", format!("{:.1}", h.armor)),
                                ("SPEED", format!("{:.2}x", h.move_speed_multiplier)),
                                ("VISION", format!("{:.0}/{:.0}m", h.vision_range, h.night_vision_range)),
                            ] {
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Center,
                                    row_gap: px(1.0),
                                    ..default()
                                })
                                .with_children(|cell| {
                                    cell.spawn((
                                        Text::new(val),
                                        TextFont { font_size: FontSize::Px(13.5), ..default() },
                                        TextColor(text_white),
                                    ));
                                    cell.spawn((
                                        Text::new(lbl),
                                        TextFont { font_size: FontSize::Px(9.5), ..default() },
                                        TextColor(text_muted),
                                    ));
                                });
                            }
                        });

                        spawn_dota_vital_bar(
                            stats,
                            "MAX HEALTH",
                            format!("{:.0}", h.max_hp),
                            format!("+{:.1}/s", h.hp_regen_per_sec),
                            accent_green,
                        );
                        spawn_dota_vital_bar(
                            stats,
                            "MAX STAMINA",
                            format!("{:.0}", h.max_stamina),
                            format!("+{:.1}/s", h.stamina_regen_per_sec),
                            accent_blue,
                        );
                    });

                    // 3. Dual 3D Rotating Weapon Turntables (Clean, Minimal, Hoverable)
                    sp.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(10.0),
                        ..default()
                    })
                    .with_children(|row| {
                        // Primary 3D Card
                        row.spawn((
                            Hovered::default(),
                            HeroSelectTooltipTrigger {
                                title: format!("PRIMARY // {}", pri_title),
                                subtitle: format!("{:?}  |  +{:.1} Dmg/Lvl  |  +{:.1}m Rng/Lvl", h.weapon.weapon_kind, h.level_growth.damage_per_level, h.level_growth.max_range_per_level),
                                body: pri_full_desc.clone(),
                                accent: accent_steel,
                            },
                            Node {
                                flex_grow: 1.0,
                                flex_basis: px(0.0),
                                padding: UiRect::all(px(7.0)),
                                border: UiRect::all(px(1.0)),
                                border_radius: BorderRadius::all(px(5.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(5.0),
                                ..default()
                            },
                            BorderColor::all(slate_border),
                            BackgroundColor(slate_card),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Node {
                                    width: percent(100),
                                    height: px(112.0),
                                    border_radius: BorderRadius::all(px(4.0)),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.03, 0.045, 0.07, 1.0)),
                            ))
                            .with_children(|vp| {
                                vp.spawn((
                                    ImageNode::new(studio.primary_image.clone()),
                                    Node { width: percent(100), height: percent(100), ..default() },
                                ));
                            });
                            card.spawn((
                                Text::new(pri_title.clone()),
                                TextFont { font_size: FontSize::Px(11.5), ..default() },
                                TextColor(text_white),
                            ));
                            card.spawn((
                                Text::new(format!("{}  |  {:.2}s  |  {:.0}m", pri_dmg_short, h.weapon.fire_rate_secs, h.weapon.max_range)),
                                TextFont { font_size: FontSize::Px(10.5), ..default() },
                                TextColor(text_muted),
                            ));
                        });

                        // Signature Pistol 3D Card
                        row.spawn((
                            Hovered::default(),
                            HeroSelectTooltipTrigger {
                                title: format!("PISTOL // {}", pst_title),
                                subtitle: pst_scale_txt.clone(),
                                body: pst_full_desc.clone(),
                                accent: accent_gold,
                            },
                            Node {
                                flex_grow: 1.0,
                                flex_basis: px(0.0),
                                padding: UiRect::all(px(7.0)),
                                border: UiRect::all(px(1.0)),
                                border_radius: BorderRadius::all(px(5.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(5.0),
                                ..default()
                            },
                            BorderColor::all(accent_gold.with_alpha(0.55)),
                            BackgroundColor(slate_card),
                        ))
                        .with_children(|card| {
                            card.spawn((
                                Node {
                                    width: percent(100),
                                    height: px(112.0),
                                    border_radius: BorderRadius::all(px(4.0)),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.03, 0.045, 0.07, 1.0)),
                            ))
                            .with_children(|vp| {
                                vp.spawn((
                                    ImageNode::new(studio.pistol_image.clone()),
                                    Node { width: percent(100), height: percent(100), ..default() },
                                ));
                            });
                            card.spawn((
                                Text::new(pst_title),
                                TextFont { font_size: FontSize::Px(11.5), ..default() },
                                TextColor(accent_gold),
                            ));
                            card.spawn((
                                Text::new(pst_short),
                                TextFont { font_size: FontSize::Px(10.0), ..default() },
                                TextColor(text_muted),
                            ));
                        });
                    });

                    // 4. Dota-Style 4-Tile Loadout & Traits Bar (Hover for Full Pop-Up Details)
                    sp.spawn(Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(5.0),
                        ..default()
                    })
                    .with_children(|bar_wrap| {
                        bar_wrap.spawn((
                            Text::new("LOADOUT & TRAITS  (HOVER FOR DETAILS)"),
                            TextFont { font_size: FontSize::Px(9.5), ..default() },
                            TextColor(text_muted),
                        ));
                        bar_wrap.spawn(Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Row,
                            column_gap: px(8.0),
                            ..default()
                        })
                        .with_children(|tiles| {
                            let tile_items = [
                                (
                                    "PRI",
                                    "PRIMARY",
                                    accent_steel,
                                    format!("PRIMARY // {}", pri_title),
                                    format!("Mag {} | Rel {:.1}s | +{:.1} Dmg/Lvl", h.weapon.magazine_size, h.weapon.reload_duration_secs, h.level_growth.damage_per_level),
                                    pri_full_desc,
                                ),
                                (
                                    pst_badge,
                                    "PISTOL",
                                    accent_gold,
                                    format!("PISTOL // {}", pst_title),
                                    pst_scale_txt,
                                    pst_full_desc,
                                ),
                                (
                                    h.grenade.kind.short_label(),
                                    "GRENADE",
                                    Color::srgb(0.76, 0.56, 0.42),
                                    format!("GRENADE // {}", h.grenade.kind.display_name()),
                                    format!("Charges x{} | CD {:.0}s | Fuse {:.1}s | AoE {:.1}m", h.grenade.max_charges, h.grenade.recharge_secs, h.grenade.fuse_secs, h.grenade.aoe_radius),
                                    grn_desc,
                                ),
                                (
                                    "ENV",
                                    "WEATHER",
                                    Color::srgb(0.45, 0.72, 0.64),
                                    "DAY / NIGHT & WEATHER".to_string(),
                                    format!("Day {:.0}m | Night {:.0}m | High Ground +{:.0}m", h.vision_range, h.night_vision_range, h.high_ground_vision_bonus),
                                    env_tooltip_body,
                                ),
                            ];

                            for (code, caption, accent, tt_title, tt_sub, tt_body) in tile_items {
                                tiles.spawn((
                                    Hovered::default(),
                                    HeroSelectTooltipTrigger {
                                        title: tt_title,
                                        subtitle: tt_sub,
                                        body: tt_body,
                                        accent,
                                    },
                                    Node {
                                        flex_grow: 1.0,
                                        flex_basis: px(0.0),
                                        height: px(54.0),
                                        border: UiRect::all(px(1.0)),
                                        border_radius: BorderRadius::all(px(5.0)),
                                        flex_direction: FlexDirection::Column,
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        row_gap: px(3.0),
                                        ..default()
                                    },
                                    BorderColor::all(accent.with_alpha(0.55)),
                                    BackgroundColor(slate_card),
                                ))
                                .with_children(|t| {
                                    t.spawn((
                                        Text::new(code),
                                        TextFont { font_size: FontSize::Px(14.0), ..default() },
                                        TextColor(accent),
                                    ));
                                    t.spawn((
                                        Text::new(caption),
                                        TextFont { font_size: FontSize::Px(9.0), ..default() },
                                        TextColor(text_muted),
                                    ));
                                });
                            }
                        });
                    });
                });
            }

            if let Ok(strip_ent) = ui.draft_strip_q.single() {
                despawn_children_of(&mut commands, strip_ent, &ui.children_q);
                commands.entity(strip_ent).with_children(|st| {
                    for (step, &slot_idx) in snap.draft_order.iter().enumerate() {
                        let p = &snap.players[slot_idx];
                        let is_active = step == snap.current_draft_step;
                        let team_col = if p.team == TeamId::Dawn {
                            Color::srgb(0.18, 0.88, 0.62)
                        } else {
                            Color::srgb(0.95, 0.34, 0.34)
                        };
                        let hero_lbl = p
                            .selected_hero_id
                            .as_deref()
                            .map(|id| config.hero_by_id(id).display_name.as_str())
                            .unwrap_or("Picking...");
                        st.spawn((
                            Node {
                                padding: UiRect::axes(px(10.0), px(5.0)),
                                border: UiRect::all(px(if is_active { 1.8 } else { 1.0 })),
                                border_radius: BorderRadius::all(px(6.0)),
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(6.0),
                                ..default()
                            },
                            BorderColor::all(if is_active { Color::srgb(0.98, 0.84, 0.30) } else { team_col.with_alpha(0.45) }),
                            BackgroundColor(if is_active { Color::srgba(0.18, 0.24, 0.34, 0.95) } else { Color::srgba(0.07, 0.10, 0.15, 0.85) }),
                        ))
                        .with_children(|chip| {
                            chip.spawn((
                                Node {
                                    width: px(8.0),
                                    height: px(8.0),
                                    border_radius: BorderRadius::all(px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(team_col),
                            ));
                            chip.spawn((
                                Text::new(format!("S{}: {}", slot_idx + 1, hero_lbl)),
                                TextFont { font_size: FontSize::Px(11.5), ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                    }
                });
            }
        }
        MatchPhase::BattleLoading => {
            if let Ok((dyn_ent, _)) = ui.dyn_root_q.single_mut() {
                despawn_children_of(&mut commands, dyn_ent, &ui.children_q);
                commands.entity(dyn_ent).with_children(|center| {
                    center.spawn(Node {
                        width: percent(96),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: px(24.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn(Node {
                            width: px(310.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(8.0),
                            ..default()
                        })
                        .with_children(|col| {
                            col.spawn((
                                Text::new("TEAM DAWN"),
                                TextFont { font_size: FontSize::Px(15.0), ..default() },
                                TextColor(Color::srgb(0.20, 0.92, 0.62)),
                            ));
                            for p in snap.players.iter().filter(|pl| pl.team == TeamId::Dawn) {
                                let h = p.selected_hero_id.as_deref().map(|id| config.hero_by_id(id)).unwrap_or_else(|| config.active_hero(0));
                                let (w_tag, w_col) = weapon_kind_short_badge(h.weapon.weapon_kind);
                                col.spawn((
                                    Node {
                                        padding: UiRect::all(px(10.0)),
                                        border: UiRect::all(px(1.5)),
                                        border_radius: BorderRadius::all(px(8.0)),
                                        flex_direction: FlexDirection::Row,
                                        justify_content: JustifyContent::SpaceBetween,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    BorderColor::all(Color::srgba(0.20, 0.90, 0.62, 0.70)),
                                    BackgroundColor(Color::srgba(0.05, 0.12, 0.11, 0.82)),
                                ))
                                .with_children(|c| {
                                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2.0), ..default() })
                                        .with_children(|t| {
                                            t.spawn((Text::new(h.display_name.clone()), TextFont { font_size: FontSize::Px(14.0), ..default() }, TextColor(Color::WHITE)));
                                            t.spawn((Text::new(format!("Slot {}  •  {}", p.slot_index + 1, w_tag)), TextFont { font_size: FontSize::Px(11.0), ..default() }, TextColor(w_col)));
                                        });
                                    c.spawn((
                                        Text::new(if p.map_loaded { "READY" } else { "LOADING" }),
                                        TextFont { font_size: FontSize::Px(11.5), ..default() },
                                        TextColor(if p.map_loaded { Color::srgb(0.32, 0.96, 0.64) } else { Color::srgb(0.98, 0.76, 0.28) }),
                                    ));
                                });
                            }
                        });

                        row.spawn((
                            Node {
                                padding: UiRect::axes(px(22.0), px(12.0)),
                                border: UiRect::all(px(2.0)),
                                border_radius: BorderRadius::all(px(14.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.98, 0.78, 0.28, 0.85)),
                            BackgroundColor(Color::srgba(0.08, 0.06, 0.12, 0.78)),
                        ))
                        .with_children(|vs| {
                            vs.spawn((
                                Text::new("VS"),
                                TextFont { font_size: FontSize::Px(34.0), ..default() },
                                TextColor(Color::srgb(0.98, 0.84, 0.34)),
                            ));
                        });

                        row.spawn(Node {
                            width: px(310.0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(8.0),
                            ..default()
                        })
                        .with_children(|col| {
                            col.spawn((
                                Text::new("TEAM DUSK"),
                                TextFont { font_size: FontSize::Px(15.0), ..default() },
                                TextColor(Color::srgb(0.95, 0.34, 0.34)),
                            ));
                            for p in snap.players.iter().filter(|pl| pl.team == TeamId::Dusk) {
                                let h = p.selected_hero_id.as_deref().map(|id| config.hero_by_id(id)).unwrap_or_else(|| config.active_hero(0));
                                let (w_tag, w_col) = weapon_kind_short_badge(h.weapon.weapon_kind);
                                col.spawn((
                                    Node {
                                        padding: UiRect::all(px(10.0)),
                                        border: UiRect::all(px(1.5)),
                                        border_radius: BorderRadius::all(px(8.0)),
                                        flex_direction: FlexDirection::Row,
                                        justify_content: JustifyContent::SpaceBetween,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    BorderColor::all(Color::srgba(0.95, 0.34, 0.34, 0.70)),
                                    BackgroundColor(Color::srgba(0.14, 0.06, 0.08, 0.82)),
                                ))
                                .with_children(|c| {
                                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2.0), ..default() })
                                        .with_children(|t| {
                                            t.spawn((Text::new(h.display_name.clone()), TextFont { font_size: FontSize::Px(14.0), ..default() }, TextColor(Color::WHITE)));
                                            t.spawn((Text::new(format!("Slot {}  •  {}", p.slot_index + 1, w_tag)), TextFont { font_size: FontSize::Px(11.0), ..default() }, TextColor(w_col)));
                                        });
                                    c.spawn((
                                        Text::new(if p.map_loaded { "READY" } else { "LOADING" }),
                                        TextFont { font_size: FontSize::Px(11.5), ..default() },
                                        TextColor(if p.map_loaded { Color::srgb(0.32, 0.96, 0.64) } else { Color::srgb(0.98, 0.76, 0.28) }),
                                    ));
                                });
                            }
                        });
                    });
                });
            }
        }
        MatchPhase::InGame => {}
    }
}

fn adaptive_ui_performance_mode_system(
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    shop_ui: Res<ShopUiState>,
    settings_ui: Res<SettingsUiState>,
    mut winit_settings: ResMut<bevy::winit::WinitSettings>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
    mut last_ui_mode: Local<Option<bool>>,
) {
    let ui_page_active = !match_flow.is_in_game() || shop_ui.is_open || settings_ui.is_open;
    if *last_ui_mode == Some(ui_page_active) {
        return;
    }
    *last_ui_mode = Some(ui_page_active);

    let perf = &config.performance;
    let target_present_mode = present_mode_from_config(perf.present_mode);

    if ui_page_active {
        *winit_settings = bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_secs_f64(1.0 / perf.ui_focused_fps_cap),
            ),
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_secs_f64(1.0 / perf.ui_unfocused_fps_cap),
            ),
        };
    } else {
        *winit_settings = bevy::winit::WinitSettings {
            focused_mode: bevy::winit::UpdateMode::Continuous,
            unfocused_mode: bevy::winit::UpdateMode::reactive_low_power(
                std::time::Duration::from_secs_f64(1.0 / perf.in_game_unfocused_fps_cap),
            ),
        };
    }
    if let Ok(mut window) = window_query.single_mut() {
        if window.present_mode != target_present_mode {
            window.present_mode = target_present_mode;
        }
    }
}


// -----------------------------------------------------------------------------
// همگام‌سازی کامل سایر بازیکنان آنلاین (انیمیشن بالاتنه/پایین‌تنه + سلاح در دست)
// -----------------------------------------------------------------------------

#[derive(SystemParam)]
struct RemoteAssetsParams<'w> {
    config: Res<'w, GameConfig>,
    asset_server: Res<'w, AssetServer>,
    gltf_assets: Res<'w, Assets<Gltf>>,
    clip_assets: Res<'w, Assets<AnimationClip>>,
    animation_graphs: ResMut<'w, Assets<AnimationGraph>>,
    hero_anim_cache: ResMut<'w, HeroModelAnimCache>,
    match_flow: Res<'w, ClientMatchFlow>,
    remote_players: Res<'w, LatestRemotePlayers>,
}

#[derive(SystemParam)]
struct RemoteHierarchyParams<'w, 's> {
    children_query: Query<'w, 's, &'static Children>,
    names_query: Query<'w, 's, &'static Name>,
    parents_query: Query<'w, 's, &'static ChildOf>,
    target_query: Query<'w, 's, (Entity, &'static mut AnimatedBy)>,
    anim_player_check_query: Query<'w, 's, (Option<&'static AnimationGraphHandle>, Option<&'static RemoteLowerAnimPlayer>), With<AnimationPlayer>>,
    hand_query: Query<'w, 's, (Entity, &'static Name), Without<RemoteWeaponAttached>>,
}

fn sync_remote_players_system(
    mut commands: Commands,
    time: Res<Time>,
    mut res: RemoteAssetsParams,
    mut hier: RemoteHierarchyParams,
    mut existing_query: Query<(Entity, &mut RemotePlayerVisual, &mut Transform, &mut Visibility)>,
    mut lower_query: Query<
        (&RemoteLowerAnimPlayer, &mut AnimationPlayer, &mut AnimationTransitions),
        Without<RemoteUpperAnimPlayer>,
    >,
    mut upper_query: Query<
        (&RemoteUpperAnimPlayer, &mut AnimationPlayer, &mut AnimationTransitions),
        Without<RemoteLowerAnimPlayer>,
    >,
) {
    if !res.match_flow.is_in_game() {
        return;
    }

    let dt = time.delta_secs();

    // Server Authority: حذف مدل‌های ناموجود در Snapshot و حذف هرگونه کلون تکراری برای یک slot_index
    let mut seen_slots: HashSet<usize> = HashSet::new();
    for (root_ent, vis_comp, _, _) in &existing_query {
        if !res.remote_players.0.iter().any(|rp| rp.slot_index == vis_comp.slot_index)
            || !seen_slots.insert(vis_comp.slot_index)
        {
            safe_despawn(&mut commands, root_ent);
        }
    }

    let mut processed_slots: HashSet<usize> = HashSet::new();
    for rp in &res.remote_players.0 {
        if !processed_slots.insert(rp.slot_index) {
            continue;
        }
        let mut root_opt: Option<Entity> = None;

        for (root_ent, mut vis_comp, mut tf, mut vis) in &mut existing_query {
            if vis_comp.slot_index == rp.slot_index {
                root_opt = Some(root_ent);
                if tf.translation.distance_squared(rp.pos) > 144.0 {
                    tf.translation = rp.pos;
                } else {
                    let pos_alpha = (1.0 - (-18.0 * dt).exp()).clamp(0.0, 1.0);
                    tf.translation = tf.translation.lerp(rp.pos, pos_alpha);
                }
                tf.scale = Vec3::splat(rp.hero_scale);

                let flat_dir = Vec3::new(rp.facing_dir.x, 0.0, rp.facing_dir.z);
                if flat_dir.length_squared() > 0.0001 {
                    let target_rot = Transform::IDENTITY
                        .looking_to(-flat_dir.normalize(), Vec3::Y)
                        .rotation;
                    let rot_alpha = (1.0 - (-14.0 * dt).exp()).clamp(0.0, 1.0);
                    tf.rotation = tf.rotation.slerp(target_rot, rot_alpha);
                }

                *vis = if rp.is_visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };

                // ۱. اتصال گراف انیمیشن Split-Body به مدل بازیکن ریموت (خوداصلاح‌شونده بر اساس model_path واقعی هیرو)
                let cached_opt = res.hero_anim_cache.ensure_loaded(
                    &rp.model_path,
                    &res.asset_server,
                    &res.gltf_assets,
                    &res.clip_assets,
                    &mut res.animation_graphs,
                );
                if let Some(assets) = cached_opt {
                    let mut existing_upper_ent = upper_query
                        .iter()
                        .find(|(up, _, _)| up.slot_index == rp.slot_index)
                        .map(|_| {
                            hier.children_query
                                .iter_descendants(root_ent)
                                .find(|&d| upper_query.get(d).is_ok())
                        })
                        .flatten();

                    let mut lower_player_ent_opt: Option<Entity> = None;

                    for desc in hier.children_query.iter_descendants(root_ent) {
                        if let Ok((graph_opt, lower_opt)) = hier.anim_player_check_query.get(desc) {
                            if upper_query.get(desc).is_ok() {
                                continue;
                            }
                            lower_player_ent_opt = Some(desc);
                            if lower_opt.is_none()
                                || graph_opt.map_or(true, |g| g.0 != assets.graph_handle)
                            {
                                commands.entity(desc).insert((
                                    AnimationGraphHandle(assets.graph_handle.clone()),
                                    AnimationTransitions::new(),
                                    RemoteLowerAnimPlayer {
                                        slot_index: rp.slot_index,
                                    },
                                ));
                            }
                        }

                        // اتصال سلاح بازیکن ریموت به دست چپش
                        if let Ok((h_ent, h_name)) = hier.hand_query.get(desc) {
                            let n = h_name.as_str().to_lowercase();
                            let is_left = n.contains("left")
                                || n.contains("_l")
                                || n.contains(".l")
                                || n.contains("l_");
                            let is_hand =
                                n.contains("hand") || n.contains("wrist") || n.contains("palm");
                            let is_finger = n.contains("thumb")
                                || n.contains("index")
                                || n.contains("middle")
                                || n.contains("ring")
                                || n.contains("pinky")
                                || n.contains("finger")
                                || n.contains("twist");
                            if is_hand && is_left && !is_finger {
                                let rp_hero_cfg = res
                                    .config
                                    .heroes
                                    .iter()
                                    .find(|h| h.id == rp.hero_id)
                                    .unwrap_or_else(|| res.config.active_hero(0));
                                let rp_w_model = if rp.weapon_kind == WeaponKind::Pistol {
                                    &rp_hero_cfg.weapon_models.pistol
                                } else {
                                    &rp_hero_cfg.weapon_models.primary
                                };
                                assert!(
                                    custom_glb_exists(&rp_w_model.model_path),
                                    "خطای بحرانی: فایل مدل GLB سلاح بازیکن مقابل '{}' پیدا نشد!",
                                    rp_w_model.model_path
                                );
                                let mut glb = glb_model_bundle(
                                    &res.asset_server,
                                    &rp_w_model.model_path,
                                    &rp_w_model.model_transform,
                                );
                                glb.1 = model_transform_to_bevy(&rp_w_model.model_transform);
                                commands.entity(h_ent).insert(RemoteWeaponAttached).with_children(|parent| {
                                    parent
                                        .spawn((
                                            HorizontalWeaponAlign {
                                                root_entity: root_ent,
                                                hand_entity: h_ent,
                                            },
                                            Transform::from_scale(Vec3::splat(res.config.weapon_tuner.initial_scale)),
                                            Visibility::Visible,
                                        ))
                                        .with_children(|w| {
                                            w.spawn(glb);
                                        });
                                });
                            }
                        }
                    }

                    if let Some(lower_desc) = lower_player_ent_opt {
                        let upper_ent = if let Some(u) = existing_upper_ent {
                            u
                        } else {
                            let u = commands
                                .spawn((
                                    AnimationPlayer::default(),
                                    AnimationGraphHandle(assets.graph_handle.clone()),
                                    AnimationTransitions::new(),
                                    RemoteUpperAnimPlayer {
                                        slot_index: rp.slot_index,
                                    },
                                ))
                                .id();
                            commands.entity(root_ent).add_child(u);
                            existing_upper_ent = Some(u);
                            u
                        };
                        let _ = existing_upper_ent;

                        for (bone_ent, mut animated_by) in &mut hier.target_query {
                            if animated_by.0 == lower_desc
                                && is_upper_body_in_hierarchy(bone_ent, &hier.names_query, &hier.parents_query)
                            {
                                animated_by.0 = upper_ent;
                            }
                        }
                    }

                    // ۲. پخش تمام انیمیشن‌های بالاتنه و پایین‌تنه با AnimationTransitions و خوداصلاحی در صورت توقف
                    let desired_lower = if rp.is_dead {
                        rp.death_anim.clone()
                    } else if let Some(ref trav) = rp.traversal_anim {
                        trav.clone()
                    } else {
                        rp.current_locomotion.clone()
                    };

                    let desired_upper = if rp.is_dead {
                        rp.death_anim.clone()
                    } else if let Some(ref trav) = rp.traversal_anim {
                        trav.clone()
                    } else if let Some(ref up) = rp.upper_anim {
                        up.clone()
                    } else {
                        rp.current_locomotion.clone()
                    };

                    let is_looping_lower = !rp.is_dead && rp.traversal_anim.is_none();
                    let lower_is_paused = desired_lower.ends_with("_paused");
                    let lower_clip_name = desired_lower.strip_suffix("_paused").unwrap_or(&desired_lower);
                    let lower_node = assets.get_or_fallback(lower_clip_name, "idle");
                    for (lp, mut player, mut trans) in &mut lower_query {
                        if lp.slot_index == rp.slot_index {
                            if vis_comp.last_lower != desired_lower
                                || (is_looping_lower && !player.is_playing_animation(lower_node))
                            {
                                let active = trans.play(&mut player, lower_node, Duration::from_millis(120));
                                if lower_is_paused {
                                    active.set_speed(0.0);
                                } else if lower_clip_name.starts_with("climbing_") {
                                    active.set_speed(res.config.hero_by_id(&rp.hero_id).wall_climb.anim_speed_scale);
                                } else {
                                    let spd = res
                                        .config
                                        .compute_locomotion_anim_speed(lower_clip_name, rp.move_speed);
                                    active.set_speed(spd);
                                }
                                if is_looping_lower {
                                    active.repeat();
                                }
                                vis_comp.last_lower = desired_lower.clone();
                            } else if !lower_is_paused
                                && !lower_clip_name.starts_with("climbing_")
                                && is_looping_lower
                            {
                                if let Some(active) = player.animation_mut(lower_node) {
                                    let spd = res
                                        .config
                                        .compute_locomotion_anim_speed(lower_clip_name, rp.move_speed);
                                    active.set_speed(spd);
                                }
                            }
                        }
                    }

                    let is_looping_upper = !rp.is_dead
                        && rp.traversal_anim.is_none()
                        && (rp.upper_anim.is_none()
                            || rp.upper_anim.as_deref() == Some("pistol_run")
                            || rp.upper_anim.as_deref() == Some("rifle_aiming_idle"));
                    let upper_is_paused = desired_upper.ends_with("_paused");
                    let upper_clip_name = desired_upper.strip_suffix("_paused").unwrap_or(&desired_upper);
                    let upper_node = assets.get_or_fallback(upper_clip_name, "idle");
                    for (up, mut player, mut trans) in &mut upper_query {
                        if up.slot_index == rp.slot_index {
                            if vis_comp.last_upper != desired_upper
                                || (is_looping_upper && !player.is_playing_animation(upper_node))
                            {
                                let active = trans.play(&mut player, upper_node, Duration::from_millis(90));
                                if desired_upper == "toss_grenade" {
                                    let throw_dur = rp.grenade_throw_duration_secs.max(0.05);
                                    let clip_dur = assets.durations.get("toss_grenade").copied().unwrap_or(throw_dur);
                                    let speed = (clip_dur / throw_dur).max(0.1);
                                    active.set_speed(speed);
                                } else if upper_is_paused {
                                    active.set_speed(0.0);
                                } else if upper_clip_name.starts_with("climbing_") {
                                    active.set_speed(res.config.hero_by_id(&rp.hero_id).wall_climb.anim_speed_scale);
                                } else if is_looping_upper {
                                    let spd = res
                                        .config
                                        .compute_locomotion_anim_speed(upper_clip_name, rp.move_speed);
                                    active.set_speed(spd);
                                }
                                if is_looping_upper {
                                    active.repeat();
                                }
                                vis_comp.last_upper = desired_upper.clone();
                            } else if !upper_is_paused
                                && !upper_clip_name.starts_with("climbing_")
                                && is_looping_upper
                            {
                                if let Some(active) = player.animation_mut(upper_node) {
                                    let spd = res
                                        .config
                                        .compute_locomotion_anim_speed(upper_clip_name, rp.move_speed);
                                    active.set_speed(spd);
                                }
                            }
                        }
                    }
                }
                break;
            }
        }

        if root_opt.is_none() {
            let gltf_scene = res.asset_server.load(format!("{}#Scene0", rp.model_path));
            commands.spawn((
                RemotePlayerVisual {
                    slot_index: rp.slot_index,
                    last_lower: String::new(),
                    last_upper: String::new(),
                },
                WorldAssetRoot(gltf_scene),
                Transform::from_translation(rp.pos).with_scale(Vec3::splat(rp.hero_scale)),
                if rp.is_visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }
}


// -----------------------------------------------------------------------------
// نوار سلامتی (سبز برای خودی / قرمز برای دشمن) + آیکون فشنگ‌های جداگانه بالای سر هر هیرو
// -----------------------------------------------------------------------------

#[derive(Component)]
struct OverheadHeroBarRoot {
    key_id: usize,
    ammo_total: u32,
    grenade_total: u32,
}

#[derive(Component)]
struct OverheadHpFill {
    key_id: usize,
}

#[derive(Component)]
struct OverheadStaminaFill {
    key_id: usize,
}

#[derive(Component)]
struct OverheadBulletPip {
    key_id: usize,
    bullet_index: u32,
}

#[derive(Component)]
struct OverheadGrenadePip {
    key_id: usize,
    grenade_index: u32,
}

#[derive(SystemParam)]
struct OverheadBarQueries<'w, 's> {
    root_q: Query<'w, 's, (Entity, &'static OverheadHeroBarRoot, &'static mut Node)>,
    hp_q: Query<'w, 's, (&'static OverheadHpFill, &'static mut Node, &'static mut BackgroundColor), (Without<OverheadHeroBarRoot>, Without<OverheadStaminaFill>)>,
    stamina_q: Query<'w, 's, (&'static OverheadStaminaFill, &'static mut Node), (Without<OverheadHeroBarRoot>, Without<OverheadHpFill>)>,
    pip_q: Query<'w, 's, (&'static OverheadBulletPip, &'static mut BackgroundColor), (Without<OverheadHeroBarRoot>, Without<OverheadHpFill>, Without<OverheadStaminaFill>, Without<OverheadGrenadePip>)>,
    gpip_q: Query<'w, 's, (&'static OverheadGrenadePip, &'static mut BackgroundColor), (Without<OverheadHeroBarRoot>, Without<OverheadHpFill>, Without<OverheadStaminaFill>, Without<OverheadBulletPip>)>,
}

fn spawn_overhead_bar(commands: &mut Commands, key_id: usize, ammo_total: u32, grenade_total: u32) {
    let total = ammo_total.max(1);
    let g_total = grenade_total.max(1);
    let pip_w = ((136.0 / total as f32) - 1.5).clamp(2.5, 10.0);

    commands
        .spawn((
            OverheadHeroBarRoot { key_id, ammo_total: total, grenade_total: g_total },
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: px(140.0),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .with_children(|root| {
            // نوار سلامتی (سبز برای خودی و هم‌تیمی، قرمز برای دشمن)
            root.spawn((
                Node {
                    width: percent(100),
                    height: px(7.5),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(2.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.05, 0.06, 0.08, 0.85)),
                BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.78)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    OverheadHpFill { key_id },
                    Node {
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.16, 0.82, 0.35)),
                ));
            });

            // نوار آبی Stamina زیر نوار سلامتی بالای سر هیرو
            root.spawn((
                Node {
                    width: percent(100),
                    height: px(4.5),
                    border: UiRect::all(px(1.0)),
                    border_radius: BorderRadius::all(px(2.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.05, 0.08, 0.14, 0.85)),
                BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.78)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    OverheadStaminaFill { key_id },
                    Node {
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.14, 0.58, 0.96)),
                ));
            });

            // ردیف آیکون فشنگ‌ها زیر نوار سلامتی (زرد = باقی‌مانده، مشکی = مصرف‌شده)
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(1.5),
                    row_gap: px(1.5),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ))
            .with_children(|row| {
                for b_idx in 0..total {
                    row.spawn((
                        OverheadBulletPip {
                            key_id,
                            bullet_index: b_idx,
                        },
                        Node {
                            width: px(pip_w),
                            height: px(8.0),
                            border_radius: BorderRadius::top(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.98, 0.80, 0.16)),
                    ));
                }
            });

            // ردیف آیکون نارنجک‌ها زیر نوار فشنگ‌ها (نارنجی = آماده، مشکی = در حال شارژ)
            root.spawn((
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(3.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ))
            .with_children(|grow| {
                for g_idx in 0..g_total {
                    grow.spawn((
                        OverheadGrenadePip {
                            key_id,
                            grenade_index: g_idx,
                        },
                        Node {
                            width: px(12.0),
                            height: px(7.0),
                            border_radius: BorderRadius::all(px(3.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.48, 0.14)),
                    ));
                }
            });
        });
}

fn update_overhead_hero_bars_system(
    mut commands: Commands,
    match_flow: Res<ClientMatchFlow>,
    spectator: Res<ClientSpectatorState>,
    render_state: Res<ClientRenderState>,
    hero_hud: Res<LatestHeroSnapshot>,
    remote_players: Res<LatestRemotePlayers>,
    remote_vis_q: Query<(&RemotePlayerVisual, &Transform)>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bars: OverheadBarQueries,
) {
    if !match_flow.is_in_game() {
        for (_, _, mut node) in &mut bars.root_q {
            node.display = Display::None;
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };

    let my_team = hero_hud.0.team;

    struct BarTarget {
        key_id: usize,
        world_head: Vec3,
        visible: bool,
        is_ally: bool,
        hp: f32,
        max_hp: f32,
        stamina: f32,
        max_stamina: f32,
        ammo_rem: u32,
        ammo_total: u32,
        grenade_rem: u32,
        grenade_total: u32,
    }

    let mut targets: Vec<BarTarget> = Vec::with_capacity(1 + remote_players.0.len());

    // ۱. خود هیروی بازیکن (فقط برای بازیکنان، نه تماشاگر!)
    if !spectator.is_spectator {
        let h = &hero_hud.0;
        targets.push(BarTarget {
            key_id: usize::MAX,
            world_head: render_state.soldier_pos + Vec3::Y * (3.15 * h.hero_scale),
            visible: !render_state.is_dead,
            is_ally: true,
            hp: h.hp,
            max_hp: h.max_hp,
            stamina: h.stamina,
            max_stamina: h.max_stamina,
            ammo_rem: h.ammo_in_mag,
            ammo_total: h.magazine_size,
            grenade_rem: h.grenade_charges,
            grenade_total: h.grenade_max_charges,
        });
    }

    let remote_pos_map: HashMap<usize, Vec3> = remote_vis_q
        .iter()
        .map(|(v, tf)| (v.slot_index, tf.translation))
        .collect();

    // ۲. سایر هیروهای بازی (با استفاده از موقعیت نرم‌شده ۶۰ FPS مدل ۳بعدی برای جلوگیری از پرش نوار سلامتی)
    for rp in &remote_players.0 {
        let smooth_pos = remote_pos_map.get(&rp.slot_index).copied().unwrap_or(rp.pos);
        targets.push(BarTarget {
            key_id: rp.slot_index,
            world_head: smooth_pos + Vec3::Y * (3.15 * rp.hero_scale),
            visible: rp.is_visible && !rp.is_dead,
            is_ally: if spectator.is_spectator {
                rp.team == TeamId::Dawn
            } else {
                rp.team == my_team
            },
            hp: rp.hp,
            max_hp: rp.max_hp,
            stamina: rp.stamina,
            max_stamina: rp.max_stamina,
            ammo_rem: rp.ammo_in_mag,
            ammo_total: rp.magazine_size,
            grenade_rem: rp.grenade_charges,
            grenade_total: rp.grenade_max_charges,
        });
    }

    for (_, root, mut node) in &mut bars.root_q {
        if !targets.iter().any(|t| t.key_id == root.key_id) {
            node.display = Display::None;
        }
    }

    for tgt in &targets {
        let mut existing_ent: Option<(Entity, u32, u32)> = None;
        for (ent, root, _) in &bars.root_q {
            if root.key_id == tgt.key_id {
                existing_ent = Some((ent, root.ammo_total, root.grenade_total));
                break;
            }
        }
        match existing_ent {
            None => {
                spawn_overhead_bar(&mut commands, tgt.key_id, tgt.ammo_total, tgt.grenade_total);
                continue;
            }
            Some((ent, cur_total, cur_gtotal)) if cur_total != tgt.ammo_total.max(1) || cur_gtotal != tgt.grenade_total.max(1) => {
                safe_despawn(&mut commands, ent);
                spawn_overhead_bar(&mut commands, tgt.key_id, tgt.ammo_total, tgt.grenade_total);
                continue;
            }
            _ => {}
        }

        let screen_opt = if tgt.visible {
            camera.world_to_viewport(cam_gtf, tgt.world_head).ok()
        } else {
            None
        };

        for (_, root, mut node) in &mut bars.root_q {
            if root.key_id == tgt.key_id {
                if let Some(sp) = screen_opt {
                    node.display = Display::Flex;
                    node.left = px(sp.x - 70.0);
                    node.top = px(sp.y - 38.0);
                } else {
                    node.display = Display::None;
                }
            }
        }

        let hp_pct = ((tgt.hp / tgt.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0);
        let hp_col = if tgt.is_ally {
            Color::srgb(0.16, 0.82, 0.35)
        } else {
            Color::srgb(0.88, 0.18, 0.18)
        };
        for (fill, mut fnode, mut fbg) in &mut bars.hp_q {
            if fill.key_id == tgt.key_id {
                fnode.width = percent(hp_pct);
                *fbg = hp_col.into();
            }
        }

        let stamina_pct = ((tgt.stamina / tgt.max_stamina.max(1.0)) * 100.0).clamp(0.0, 100.0);
        for (sfill, mut snode) in &mut bars.stamina_q {
            if sfill.key_id == tgt.key_id {
                snode.width = percent(stamina_pct);
            }
        }

        let yellow_bullet = Color::srgb(0.98, 0.80, 0.16);
        let used_black = Color::srgb(0.06, 0.06, 0.08);
        for (pip, mut pbg) in &mut bars.pip_q {
            if pip.key_id == tgt.key_id {
                *pbg = if pip.bullet_index < tgt.ammo_rem {
                    yellow_bullet.into()
                } else {
                    used_black.into()
                };
            }
        }

        let orange_grenade = Color::srgb(1.0, 0.48, 0.14);
        for (gpip, mut gbg) in &mut bars.gpip_q {
            if gpip.key_id == tgt.key_id {
                *gbg = if gpip.grenade_index < tgt.grenade_rem {
                    orange_grenade.into()
                } else {
                    used_black.into()
                };
            }
        }
    }
}

// -----------------------------------------------------------------------------
// همگام‌سازی بصری سربازان لاین (GLB + انیمیشن‌های run/idle/fire/die + هایلایت قرمز + نوار سلامتی)
// -----------------------------------------------------------------------------

#[derive(Component)]
struct CreepVisual {
    creep_id: u64,
    last_anim: Option<CreepAnimState>,
    is_highlighted: bool,
    rig_bound: bool,
    weapon_attached: bool,
}

#[derive(Component)]
struct CreepAnimPlayer {
    creep_id: u64,
}

#[derive(Component)]
struct CreepSavedMaterial(Handle<StandardMaterial>);

#[derive(Component)]
struct CreepWeaponAttached;

fn spawn_creep_rifle_on_hand(
    commands: &mut Commands,
    root_ent: Entity,
    hand_ent: Entity,
    team: TeamId,
    tuner: &moba_shared::WeaponTunerConfig,
    shared_fx: &SharedFxAssets,
) {
    let (body_mat, accent_mat) = match team {
        TeamId::Dawn => (&shared_fx.creep_rifle_body_dawn, &shared_fx.creep_rifle_accent_dawn),
        TeamId::Dusk => (&shared_fx.creep_rifle_body_dusk, &shared_fx.creep_rifle_accent_dusk),
        TeamId::Neutral => (&shared_fx.creep_rifle_body_neutral, &shared_fx.creep_rifle_accent_neutral),
    };
    let off = tuner.initial_offset;
    let rot_d = tuner.initial_rotation_deg;
    let root_tf = Transform::from_xyz(off.0, off.1, off.2)
        .with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            rot_d.1.to_radians(),
            rot_d.0.to_radians(),
            rot_d.2.to_radians(),
        ))
        .with_scale(Vec3::splat(tuner.initial_scale));

    commands
        .entity(hand_ent)
        .insert(CreepWeaponAttached)
        .with_children(|parent| {
            parent.spawn((
                HorizontalWeaponAlign {
                    root_entity: root_ent,
                    hand_entity: hand_ent,
                },
                root_tf,
                Visibility::Visible,
            )).with_children(|weapon| {
                for (mesh_h, part_tf, is_accent) in &shared_fx.creep_rifle_parts {
                    let mat_h = if *is_accent { accent_mat.clone() } else { body_mat.clone() };
                    weapon.spawn((
                        Mesh3d(mesh_h.clone()),
                        MeshMaterial3d(mat_h),
                        *part_tf,
                        NotShadowCaster,
                    ));
                }
            });
        });
}

#[derive(Component)]
struct OverheadCreepBarRoot {
    creep_id: u64,
}

#[derive(Component)]
struct OverheadCreepHpFill {
    creep_id: u64,
}

#[derive(SystemParam)]
struct CreepAssetParams<'w> {
    config: Res<'w, GameConfig>,
    shared_fx: Res<'w, SharedFxAssets>,
    asset_server: Res<'w, AssetServer>,
    match_flow: Res<'w, ClientMatchFlow>,
    render_state: Res<'w, ClientRenderState>,
    latest_creeps: Res<'w, LatestCreeps>,
    gltf_assets: Res<'w, Assets<Gltf>>,
    clip_assets: Res<'w, Assets<AnimationClip>>,
    animation_graphs: ResMut<'w, Assets<AnimationGraph>>,
    creep_anim_cache: ResMut<'w, CreepModelAnimCache>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

#[allow(clippy::too_many_arguments)]
fn sync_lane_creeps_system(
    mut commands: Commands,
    time: Res<Time>,
    mut res: CreepAssetParams,
    children_query: Query<&Children>,
    hand_query: Query<(Entity, &Name), Without<CreepWeaponAttached>>,
    player_check_query: Query<(Option<&CreepAnimPlayer>, Option<&AnimationGraphHandle>), With<AnimationPlayer>>,
    mut anim_player_query: Query<(&CreepAnimPlayer, &mut AnimationPlayer, &mut AnimationTransitions)>,
    mut existing_query: Query<(Entity, &mut CreepVisual, &mut Transform, &mut Visibility)>,
    cam_query: Query<&Transform, (With<MobaCamera>, Without<CreepVisual>)>,
    mut mat_mesh_query: Query<(
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&CreepSavedMaterial>,
    )>,
) {
    // ۱. ساخت تدریجی گراف انیمیشن برای هر مدل سرباز (تیم Dawn، تیم Dusk و تمام انواع سربازان کمپ‌های جنگلی)
    res.creep_anim_cache.build_pending(
        &res.gltf_assets,
        &res.clip_assets,
        &mut res.animation_graphs,
    );

    if !res.match_flow.is_in_game() {
        return;
    }

    let dt = time.delta_secs();
    let creep_map: HashMap<u64, &CreepSnapshot> =
        res.latest_creeps.0.iter().map(|c| (c.id, c)).collect();
    let mut seen_ids = HashSet::with_capacity(res.latest_creeps.0.len());
    let cam_pos = cam_query.iter().next().map(|c| c.translation);
    const MAX_CREEP_ANIM_DIST_SQ: f32 = 75.0 * 75.0;
    let mut anim_targets: HashMap<u64, (&str, CreepAnimState, bool)> =
        HashMap::with_capacity(res.latest_creeps.0.len());

    for (root_ent, mut vis_comp, mut tf, mut vis) in &mut existing_query {
        let Some(&cs) = creep_map.get(&vis_comp.creep_id) else {
            safe_despawn(&mut commands, root_ent);
            continue;
        };
        seen_ids.insert(cs.id);

        if tf.translation.distance_squared(cs.pos) > 144.0 {
            tf.translation = cs.pos;
        } else {
            let creep_alpha = (1.0 - (-18.0 * dt).exp()).clamp(0.0, 1.0);
            tf.translation = tf.translation.lerp(cs.pos, creep_alpha);
        }
        let c_scale = cs
            .creep_type_id
            .as_deref()
            .and_then(|tid| res.config.neutral_camps.creep_types.get(tid))
            .map(|ct| ct.scale)
            .unwrap_or(res.config.creeps.scale)
            * cs.scale_multiplier;
        tf.scale = Vec3::splat(c_scale);

        let flat_dir = Vec3::new(cs.facing_dir.x, 0.0, cs.facing_dir.z);
        if flat_dir.length_squared() > 0.0001 {
            let target_rot = Transform::IDENTITY
                .looking_to(-flat_dir.normalize(), Vec3::Y)
                .rotation;
            let rot_alpha = (1.0 - (-16.0 * dt).exp()).clamp(0.0, 1.0);
            tf.rotation = tf.rotation.slerp(target_rot, rot_alpha);
        }

        *vis = if cs.is_visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };

        // ۲. اتصال و خوداصلاحی گراف انیمیشن برای سربازان لاین و کمپ‌های جنگلی
        let anim_key: &str = if let Some(ref tid) = cs.creep_type_id {
            tid.as_str()
        } else if cs.team == TeamId::Dusk {
            "lane_dusk"
        } else {
            "lane_dawn"
        };

        let rd = &res.config.neutral_camps.roshan_dragon;
        let is_dragon_no_rifle = rd.disable_hand_rifle
            && cs.creep_type_id.as_deref() == Some(rd.creep_type_id.as_str());
        if is_dragon_no_rifle {
            vis_comp.weapon_attached = true;
        }
        if !vis_comp.weapon_attached {
            for desc in children_query.iter_descendants(root_ent) {
                if let Ok((h_ent, h_name)) = hand_query.get(desc) {
                    let n = h_name.as_str().to_lowercase();
                    let is_left =
                        n.contains("left") || n.contains("_l") || n.contains(".l") || n.contains("l_");
                    let is_hand = n.contains("hand") || n.contains("wrist") || n.contains("palm");
                    let is_finger = n.contains("thumb")
                        || n.contains("index")
                        || n.contains("middle")
                        || n.contains("ring")
                        || n.contains("pinky")
                        || n.contains("finger")
                        || n.contains("twist");
                    if is_hand && is_left && !is_finger {
                        spawn_creep_rifle_on_hand(
                            &mut commands,
                            root_ent,
                            h_ent,
                            cs.team,
                            &res.config.weapon_tuner,
                            &res.shared_fx,
                        );
                        vis_comp.weapon_attached = true;
                        break;
                    }
                }
            }
        }

        if let Some(team_anim) = res.creep_anim_cache.graphs.get(anim_key) {
            if !vis_comp.rig_bound {
                let mut found_player = false;
                for desc in children_query.iter_descendants(root_ent) {
                    if let Ok((cp_opt, graph_opt)) = player_check_query.get(desc) {
                        found_player = true;
                        let needs_bind = cp_opt.is_none()
                            || graph_opt.map_or(true, |g| g.0 != team_anim.graph_handle);
                        if needs_bind {
                            commands.entity(desc).insert((
                                AnimationGraphHandle(team_anim.graph_handle.clone()),
                                AnimationTransitions::new(),
                                CreepAnimPlayer { creep_id: cs.id },
                            ));
                        }
                    }
                }
                if found_player {
                    vis_comp.rig_bound = true;
                }
            }

            let is_anim_active = cs.is_visible
                && cam_pos.map_or(true, |cp| cp.distance_squared(cs.pos) <= MAX_CREEP_ANIM_DIST_SQ);
            let state_changed = vis_comp.last_anim != Some(cs.anim_state);
            if is_anim_active && state_changed {
                vis_comp.last_anim = Some(cs.anim_state);
            }
            anim_targets.insert(cs.id, (anim_key, cs.anim_state, is_anim_active));
        }

        // هایلایت قرمز ملایم روی سرباز هدف هنگام قرار گرفتن نشانه‌گر موس روی آن
        let should_highlight = !cs.is_dead && res.render_state.hovered_creep_id == Some(cs.id);
        if vis_comp.is_highlighted != should_highlight {
            let tint = res.config.creeps.hovered_tint_emissive_rgb;
            let mut apply_tint = |ent: Entity| {
                let Ok((mut mat_comp, saved_opt)) = mat_mesh_query.get_mut(ent) else {
                    return;
                };
                if should_highlight {
                    if saved_opt.is_none() {
                        let orig_h = mat_comp.0.clone();
                        if let Some(mut cloned) = res.materials.get(&orig_h).cloned() {
                            cloned.emissive = LinearRgba::new(tint.0, tint.1, tint.2, 1.0);
                            cloned.base_color = cloned.base_color.mix(&Color::srgb(1.0, 0.35, 0.30), 0.35);
                            mat_comp.0 = res.materials.add(cloned);
                            commands.entity(ent).insert(CreepSavedMaterial(orig_h));
                        }
                    }
                } else if let Some(saved) = saved_opt {
                    mat_comp.0 = saved.0.clone();
                    commands.entity(ent).remove::<CreepSavedMaterial>();
                }
            };
            apply_tint(root_ent);
            for desc in children_query.iter_descendants(root_ent) {
                apply_tint(desc);
            }
            vis_comp.is_highlighted = should_highlight;
        }
    }

    // اعمال انیمیشن سربازان در یک عبور O(N) و توقف استخوان‌سازی برای سربازان خارج از دید یا مه جنگ
    for (cp, mut player, mut trans) in &mut anim_player_query {
        let Some(&(anim_key, anim_state, is_anim_active)) = anim_targets.get(&cp.creep_id) else {
            continue;
        };
        if !is_anim_active {
            player.pause_all();
            continue;
        }
        player.resume_all();
        if let Some(team_anim) = res.creep_anim_cache.graphs.get(anim_key) {
            let target_node = match anim_state {
                CreepAnimState::Run => team_anim.run_node,
                CreepAnimState::Idle => team_anim.idle_node,
                CreepAnimState::Fire => team_anim.fire_node,
                CreepAnimState::Roar => team_anim.roar_node.unwrap_or(team_anim.idle_node),
                CreepAnimState::Die => team_anim.die_node,
            };
            let is_dragon = anim_key == res.config.neutral_camps.roshan_dragon.creep_type_id;
            let is_looping = anim_state != CreepAnimState::Die
                && anim_state != CreepAnimState::Roar
                && !(is_dragon && anim_state == CreepAnimState::Fire);
            if !player.is_playing_animation(target_node) {
                let active = trans.play(&mut player, target_node, Duration::from_millis(100));
                if is_looping {
                    active.repeat();
                }
            }
        }
    }

    // اسپاون مدل GLB سربازان جدید
    for cs in &res.latest_creeps.0 {
        if seen_ids.contains(&cs.id) {
            continue;
        }
        let (c_model, c_scale) = cs
            .creep_type_id
            .as_deref()
            .and_then(|tid| res.config.neutral_camps.creep_types.get(tid))
            .map(|ct| (ct.model_path.as_str(), ct.scale))
            .unwrap_or_else(|| {
                (
                    res.config.creeps.model_path_for_team(cs.team),
                    res.config.creeps.scale,
                )
            });
        let scene_h = res.asset_server.load(format!("{}#Scene0", c_model));
        commands.spawn((
            CreepVisual {
                creep_id: cs.id,
                last_anim: None,
                is_highlighted: false,
                rig_bound: false,
                weapon_attached: false,
            },
            WorldAssetRoot(scene_h),
            Transform::from_translation(cs.pos).with_scale(Vec3::splat(c_scale * cs.scale_multiplier)),
            if cs.is_visible {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
        ));
    }
}

#[allow(clippy::type_complexity)]
fn update_overhead_creep_bars_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    latest_creeps: Res<LatestCreeps>,
    creep_vis_q: Query<(&CreepVisual, &Transform)>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bar_root_q: Query<(Entity, &OverheadCreepBarRoot, &mut Node)>,
    mut bar_fill_q: Query<
        (&OverheadCreepHpFill, &mut Node, &mut BackgroundColor),
        Without<OverheadCreepBarRoot>,
    >,
    mut creep_idx_map: Local<HashMap<u64, usize>>,
    mut creep_pos_map: Local<HashMap<u64, Vec3>>,
    mut existing_bars: Local<HashMap<u64, Entity>>,
) {
    if !match_flow.is_in_game() {
        for (_, _, mut node) in &mut bar_root_q {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };
    let cam_pos = cam_gtf.translation();
    let max_bar_dist_sq = config.performance.overhead_bars_max_camera_distance
        * config.performance.overhead_bars_max_camera_distance;

    let my_team = hero_hud.0.team;
    creep_idx_map.clear();
    for (idx, c) in latest_creeps.0.iter().enumerate() {
        creep_idx_map.insert(c.id, idx);
    }
    creep_pos_map.clear();
    for (v, tf) in &creep_vis_q {
        creep_pos_map.insert(v.creep_id, tf.translation);
    }
    existing_bars.clear();

    for (ent, root, mut node) in &mut bar_root_q {
        let Some(&c_idx) = creep_idx_map.get(&root.creep_id) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        let cs = &latest_creeps.0[c_idx];
        existing_bars.insert(root.creep_id, ent);

        if cs.is_dead || !cs.is_visible {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        }

        let smooth_pos = creep_pos_map.get(&cs.id).copied().unwrap_or(cs.pos);
        if smooth_pos.distance_squared(cam_pos) > max_bar_dist_sq {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        }

        let c_height = cs
            .creep_type_id
            .as_deref()
            .and_then(|tid| config.neutral_camps.creep_types.get(tid))
            .map(|ct| ct.hitbox_height)
            .unwrap_or(config.creeps.hitbox_height);
        let world_head = smooth_pos + Vec3::Y * (c_height + 0.45);
        if let Ok(sp) = camera.world_to_viewport(cam_gtf, world_head) {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            let new_left = px((sp.x - 28.0).round());
            let new_top = px((sp.y - 12.0).round());
            if node.left != new_left {
                node.left = new_left;
            }
            if node.top != new_top {
                node.top = new_top;
            }
        } else if node.display != Display::None {
            node.display = Display::None;
        }
    }

    for cs in &latest_creeps.0 {
        if !existing_bars.contains_key(&cs.id) && !cs.is_dead {
            let cid = cs.id;
            commands
                .spawn((
                    OverheadCreepBarRoot { creep_id: cid },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(56.0),
                        height: px(6.5),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(2.0)),
                        overflow: Overflow::clip(),
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.04, 0.05, 0.07, 0.9)),
                    BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.80)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        OverheadCreepHpFill { creep_id: cid },
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.18, 0.84, 0.38)),
                    ));
                });
        }
    }

    for (fill, mut fnode, mut fbg) in &mut bar_fill_q {
        if let Some(&c_idx) = creep_idx_map.get(&fill.creep_id) {
            let cs = &latest_creeps.0[c_idx];
            let pct = (((cs.hp / cs.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0) * 2.0).round() * 0.5;
            let next_w = percent(pct);
            if fnode.width != next_w {
                fnode.width = next_w;
            }
            let next_col = if cs.team == my_team {
                if cs.is_deniable {
                    Color::srgb(0.95, 0.78, 0.18)
                } else {
                    Color::srgb(0.18, 0.84, 0.38)
                }
            } else if cs.team == TeamId::Neutral {
                Color::srgb(0.96, 0.56, 0.14)
            } else {
                Color::srgb(0.90, 0.20, 0.20)
            };
            if fbg.0 != next_col {
                fbg.0 = next_col;
            }
        }
    }
}


// -----------------------------------------------------------------------------
// نوار بالای وسط صفحه (مشابه Dota 2): زمان بازی + عکس هیروهای دو تیم Dawn و Dusk
// -----------------------------------------------------------------------------

#[derive(Component)]
struct TopMatchHudRoot;

#[derive(Component)]
struct TopMatchClockText;

#[derive(Component)]
struct TopDayNightOrb;

#[derive(Component)]
struct TopWeatherBadge;

#[derive(Component)]
struct TopWeatherLabel;

#[derive(Component)]
struct TopDayNightCrescent;

#[derive(Component)]
struct TopDayNightLabel;

#[derive(Component)]
struct TopDawnKillsText;

#[derive(Component)]
struct TopDuskKillsText;

#[derive(Component)]
struct TopDawnPortraitsRow;

#[derive(Component)]
struct TopDuskPortraitsRow;

#[derive(Clone)]
struct HeroKillFeedItem {
    killer_hero_id: Option<String>,
    killer_name: String,
    killer_team: TeamId,
    victim_hero_id: String,
    victim_name: String,
    victim_team: TeamId,
    rewards: Vec<HeroKillRewardEntry>,
    timer: f32,
}

#[derive(Resource, Default)]
struct LatestHeroKillFeed(Vec<HeroKillFeedItem>);

#[derive(Component)]
struct HeroKillFeedRoot;

#[derive(Resource, Default)]
struct TopBarPopulatedSignature(Vec<(usize, String, bool)>);

fn spawn_top_match_hud_ui(commands: &mut Commands) {
    commands.init_resource::<TopBarPopulatedSignature>();
    commands
        .spawn((
            TopMatchHudRoot,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(8.0),
                width: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                column_gap: px(10.0),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|root| {
            // تیم غرب (Dawn - زمردی)
            root.spawn((
                TopDawnPortraitsRow,
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));

            // تعداد کل کیل‌های تیم Dawn (چپ زمان بازی)
            root.spawn((
                Pickable::IGNORE,
                Node {
                    padding: UiRect::axes(px(11.0), px(7.0)),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(8.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(Color::srgb(0.20, 0.85, 0.56)),
                BackgroundColor(Color::srgba(0.05, 0.16, 0.12, 0.92)),
            ))
            .with_children(|k| {
                k.spawn((
                    TopDawnKillsText,
                    Text::new("0"),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.32, 0.98, 0.65)),
                ));
            });

            // ستون مرکزی: آیکون خورشید/ماه بالای زمان بازی (MM:SS)
            root.spawn((
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(3.0),
                    ..default()
                },
            ))
            .with_children(|center_col| {
                // نشانگر خورشید / ماه با افکت درخشش
                center_col
                    .spawn((
                        Pickable::IGNORE,
                        Node {
                            padding: UiRect::axes(px(10.0), px(3.0)),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(6.0),
                            border: UiRect::all(px(1.2)),
                            border_radius: BorderRadius::all(px(12.0)),
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.98, 0.78, 0.25, 0.85)),
                        BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.90)),
                    ))
                    .with_children(|badge| {
                        badge
                            .spawn((
                                TopDayNightOrb,
                                Node {
                                    width: px(16.0),
                                    height: px(16.0),
                                    border: UiRect::all(px(2.0)),
                                    border_radius: BorderRadius::all(px(8.0)),
                                    ..default()
                                },
                                BorderColor::all(Color::srgba(1.0, 0.92, 0.45, 0.95)),
                                BackgroundColor(Color::srgb(1.0, 0.82, 0.22)),
                            ))
                            .with_children(|orb| {
                                orb.spawn((
                                    TopDayNightCrescent,
                                    Node {
                                        position_type: PositionType::Absolute,
                                        top: px(-2.0),
                                        right: px(-2.0),
                                        width: px(11.0),
                                        height: px(11.0),
                                        border_radius: BorderRadius::all(px(5.5)),
                                        display: Display::None,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 1.0)),
                                ));
                            });
                        badge.spawn((
                            TopDayNightLabel,
                            Text::new("DAY"),
                            TextFont {
                                font_size: FontSize::Px(10.5),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.88, 0.48)),
                        ));
                        badge.spawn((
                            TopWeatherBadge,
                            Node {
                                padding: UiRect::left(px(6.0)),
                                border: UiRect::left(px(1.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.55, 0.65, 0.80, 0.45)),
                        ))
                        .with_children(|wb| {
                            wb.spawn((
                                TopWeatherLabel,
                                Text::new("CLEAR"),
                                TextFont {
                                    font_size: FontSize::Px(10.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.86, 0.92, 0.98)),
                            ));
                        });
                    });

                // ساعت مرکزی بازی (MM:SS)
                center_col
                    .spawn((
                        Pickable::IGNORE,
                        Node {
                            padding: UiRect::axes(px(16.0), px(6.0)),
                            border: UiRect::all(px(1.5)),
                            border_radius: BorderRadius::all(px(8.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.65, 0.72, 0.80, 0.85)),
                        BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.92)),
                    ))
                    .with_children(|clock| {
                        clock.spawn((
                            TopMatchClockText,
                            Text::new("00:00"),
                            TextFont {
                                font_size: FontSize::Px(18.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.98, 0.94, 0.76)),
                        ));
                    });
            });

            // تعداد کل کیل‌های تیم Dusk (راست زمان بازی)
            root.spawn((
                Pickable::IGNORE,
                Node {
                    padding: UiRect::axes(px(11.0), px(7.0)),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(8.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(Color::srgb(0.92, 0.28, 0.24)),
                BackgroundColor(Color::srgba(0.20, 0.06, 0.07, 0.92)),
            ))
            .with_children(|k| {
                k.spawn((
                    TopDuskKillsText,
                    Text::new("0"),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.36, 0.32)),
                ));
            });

            // تیم شرق (Dusk - یاقوتی)
            root.spawn((
                TopDuskPortraitsRow,
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
        });
}

fn hero_initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace().take(2) {
        if let Some(ch) = word.chars().next() {
            out.push(ch.to_ascii_uppercase());
        }
    }
    if out.is_empty() {
        "H".to_string()
    } else {
        out
    }
}

fn spawn_portrait_card(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    hero: &TopBarHeroInfo,
) {
    let border_col = if hero.is_disconnected {
        Color::srgb(0.84, 0.20, 0.20)
    } else if hero.is_dead {
        Color::srgb(0.35, 0.35, 0.38)
    } else if hero.team == TeamId::Dawn {
        Color::srgb(0.20, 0.85, 0.56)
    } else {
        Color::srgb(0.92, 0.28, 0.24)
    };
    let bg_col = if hero.is_disconnected {
        Color::srgba(0.08, 0.08, 0.10, 0.72)
    } else if hero.is_dead {
        Color::srgba(0.10, 0.10, 0.12, 0.85)
    } else if hero.team == TeamId::Dawn {
        Color::srgba(0.08, 0.24, 0.18, 0.92)
    } else {
        Color::srgba(0.26, 0.09, 0.09, 0.92)
    };

    parent
        .spawn((
            Pickable::IGNORE,
            Node {
                width: px(50.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2.0),
                ..default()
            },
        ))
        .with_children(|card| {
            card.spawn((
                Pickable::IGNORE,
                Node {
                    width: px(50.0),
                    height: px(36.0),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(4.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(border_col),
                BackgroundColor(bg_col),
            ))
            .with_children(|frame| {
                if custom_glb_exists(&hero.portrait_path) {
                    frame.spawn((
                        ImageNode::new(asset_server.load(&hero.portrait_path)),
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                    ));
                    if hero.is_dead && hero.respawn_remaining > 0.0 {
                        frame.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                width: percent(100),
                                height: percent(100),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.05, 0.05, 0.07, 0.72)),
                        ))
                        .with_children(|ov| {
                            ov.spawn((
                                Text::new(format!("{}", hero.respawn_remaining.ceil() as u32)),
                                TextFont {
                                    font_size: FontSize::Px(16.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.35, 0.32)),
                            ));
                        });
                    }
                } else {
                    frame.spawn((
                        Text::new(if hero.is_dead && hero.respawn_remaining > 0.0 {
                            format!("{}", hero.respawn_remaining.ceil() as u32)
                        } else {
                            hero_initials(&hero.display_name)
                        }),
                        TextFont {
                            font_size: FontSize::Px(if hero.is_dead { 16.0 } else { 14.0 }),
                            ..default()
                        },
                        TextColor(if hero.is_disconnected {
                            Color::srgba(0.55, 0.55, 0.58, 0.70)
                        } else if hero.is_dead {
                            Color::srgb(1.0, 0.35, 0.32)
                        } else {
                            Color::WHITE
                        }),
                    ));
                }
                if hero.is_disconnected {
                    frame.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: percent(100),
                            height: percent(100),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.04, 0.04, 0.06, 0.62)),
                    ))
                    .with_children(|dc| {
                        // خط قرمز افقی روی کارت بازیکن دیسکانکت‌شده
                        dc.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0.0),
                                width: percent(100),
                                height: px(3.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.98, 0.20, 0.20)),
                        ));
                    });
                }
            });

            // نوار سلامتی کوچک زیر عکس هم‌تیمی‌ها
            if let Some(hp_r) = hero.hp_ratio {
                card.spawn((
                    Pickable::IGNORE,
                    Node {
                        width: px(50.0),
                        height: px(4.5),
                        border_radius: BorderRadius::all(px(2.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.10, 0.12, 0.14)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        Node {
                            width: percent((hp_r * 100.0).clamp(0.0, 100.0)),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.18, 0.84, 0.38)),
                    ));
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
#[derive(SystemParam)]
struct DayNightVisualQueries<'w, 's> {
    dir_light_q: Query<'w, 's, &'static mut DirectionalLight>,
    fog_q: Query<'w, 's, &'static mut DistanceFog, With<MobaCamera>>,
    orb_q: Query<'w, 's, (&'static mut BackgroundColor, &'static mut BorderColor), With<TopDayNightOrb>>,
    crescent_q: Query<'w, 's, &'static mut Node, With<TopDayNightCrescent>>,
    label_q: Query<'w, 's, (&'static mut Text, &'static mut TextColor), With<TopDayNightLabel>>,
    weather_label_q: Query<'w, 's, (&'static mut Text, &'static mut TextColor), (With<TopWeatherLabel>, Without<TopDayNightLabel>)>,
}

fn day_night_cycle_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    top_bar: Res<LatestTopBarState>,
    mut weather_flash: ResMut<WeatherLightningFlashState>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut snow_state: ResMut<vfx_client::SnowAccumulationState>,
    mut q: DayNightVisualQueries,
    mut last_is_night: Local<Option<bool>>,
    mut rain_blend: Local<f32>,
    mut snow_blend: Local<f32>,
) {
    if !match_flow.is_in_game() {
        *last_is_night = None;
        *rain_blend = 0.0;
        *snow_blend = 0.0;
        weather_flash.remaining_secs = 0.0;
        return;
    }

    let dt = time.delta_secs();
    let elapsed = top_bar.match_elapsed_secs;
    let is_night = config.is_night_at(elapsed);
    let blend = config.day_night_blend_at(elapsed);
    let cur_weather = top_bar.current_weather.unwrap_or(config.weather.initial_weather);

    // پخش صدای تغییر فاز شب و روز
    if let Some(prev) = *last_is_night {
        if prev != is_night {
            let (sound_path, vol) = if is_night {
                (&config.day_night.night_start_sound, config.day_night.night_start_volume)
            } else {
                (&config.day_night.day_start_sound, config.day_night.day_start_volume)
            };
            if client_assets_dir().join(sound_path).is_file() {
                commands.spawn((
                    AudioPlayer::new(asset_server.load(sound_path)),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(vol)),
                ));
            }
        }
    }
    *last_is_night = Some(is_night);

    // انتقال نرم بین آب و هواها (Clear بدون تغییر روی نور و مه فعلی)
    let w_cfg = &config.weather;
    let trans_rate = dt / w_cfg.transition_duration_secs.max(0.1);
    let target_rain = if cur_weather == WeatherKind::Rainy { 1.0 } else { 0.0 };
    let target_snow = if cur_weather == WeatherKind::Snowy { 1.0 } else { 0.0 };
    if *rain_blend < target_rain {
        *rain_blend = (*rain_blend + trans_rate).min(target_rain);
    } else {
        *rain_blend = (*rain_blend - trans_rate).max(target_rain);
    }
    if *snow_blend < target_snow {
        *snow_blend = (*snow_blend + trans_rate).min(target_snow);
    } else {
        *snow_blend = (*snow_blend - trans_rate).max(target_snow);
    }

    // محاسبه فلش رعد و برق (دوبار چشمک‌زدن سریع و طبیعی)
    let mut flash_alpha = 0.0_f32;
    if weather_flash.remaining_secs > 0.0 {
        weather_flash.remaining_secs = (weather_flash.remaining_secs - dt).max(0.0);
        let prog = 1.0 - (weather_flash.remaining_secs / weather_flash.total_secs.max(0.05));
        let pulse_a = (1.0 - (prog * 3.8).min(1.0)).max(0.0);
        let pulse_b = if prog > 0.25 && prog < 0.72 {
            ((prog - 0.25) / 0.47 * std::f32::consts::PI).sin() * 0.75
        } else {
            0.0
        };
        flash_alpha = (pulse_a.max(pulse_b) * weather_flash.intensity).clamp(0.0, 1.2);
    }

    // تغییر نرم نور خورشید به مهتاب شبانه + تاثیر آب و هوا + رعد و برق
    let dn = &config.day_night;
    let day_dir_col = Vec3::new(1.0, 0.96, 0.88);
    let night_dir_col = Vec3::new(dn.night_directional_color_rgb.0, dn.night_directional_color_rgb.1, dn.night_directional_color_rgb.2);
    let mut dir_col = day_dir_col.lerp(night_dir_col, blend);
    let mut dir_illum = config.lighting.directional_illuminance + (dn.night_directional_illuminance - config.lighting.directional_illuminance) * blend;

    snow_state.night_blend = blend;
    let snow_acc = &w_cfg.snow_accumulation;
    // شدت اتمسفر برفی هم از بارش و هم از برفِ نشسته روی زمین پیروی می‌کند
    let snow_atm = (*snow_blend).max(snow_state.snow_amount);
    let day_snow_atm = snow_atm * (1.0 - blend);
    let night_snow_atm = snow_atm * blend;

    // در شب، باران نورپردازی و مه شبانه را تغییر نمی‌دهد (فقط قطرات باران نمایش داده می‌شوند)
    let day_rain_atm = *rain_blend * (1.0 - blend);
    let rain_dir_col = Vec3::new(w_cfg.rain_directional_color_rgb.0, w_cfg.rain_directional_color_rgb.1, w_cfg.rain_directional_color_rgb.2);
    let snow_day_dir_col = Vec3::new(w_cfg.snow_directional_color_rgb.0, w_cfg.snow_directional_color_rgb.1, w_cfg.snow_directional_color_rgb.2);
    let snow_night_dir_col = Vec3::new(0.76, 0.86, 1.0);
    dir_col = dir_col
        .lerp(rain_dir_col, day_rain_atm * 0.45)
        .lerp(snow_day_dir_col, day_snow_atm * 0.65)
        .lerp(snow_night_dir_col, night_snow_atm * 0.68);
    dir_illum *= 1.0 + (w_cfg.rain_directional_illuminance_mult - 1.0) * day_rain_atm;
    dir_illum *= 1.0 + (w_cfg.snow_directional_illuminance_mult - 1.0) * day_snow_atm;
    dir_illum *= 1.0 + (snow_acc.night_directional_illuminance_mult - 1.0) * night_snow_atm;

    let flash_col = Vec3::new(w_cfg.lightning_flash_color_rgb.0, w_cfg.lightning_flash_color_rgb.1, w_cfg.lightning_flash_color_rgb.2);
    if flash_alpha > 0.001 {
        dir_col = dir_col.lerp(flash_col, flash_alpha.min(1.0));
        dir_illum += w_cfg.lightning_flash_directional_illuminance * flash_alpha;
    }

    for mut light in &mut q.dir_light_q {
        light.color = Color::srgb(dir_col.x, dir_col.y, dir_col.z);
        light.illuminance = dir_illum;
    }

    // تغییر نرم نور محیطی (GlobalAmbientLight): روز آفتابی برفی روشن + شب روشن‌شده از بازتاب برف
    let day_amb = Vec3::new(config.lighting.ambient_color_rgb.0, config.lighting.ambient_color_rgb.1, config.lighting.ambient_color_rgb.2);
    let night_amb = Vec3::new(dn.night_ambient_color_rgb.0, dn.night_ambient_color_rgb.1, dn.night_ambient_color_rgb.2);
    let mut amb_col = day_amb.lerp(night_amb, blend);
    let mut amb_bright = config.lighting.ambient_brightness + (dn.night_ambient_brightness - config.lighting.ambient_brightness) * blend;

    let rain_amb_col = Vec3::new(w_cfg.rain_ambient_color_rgb.0, w_cfg.rain_ambient_color_rgb.1, w_cfg.rain_ambient_color_rgb.2);
    let snow_day_amb_col = Vec3::new(w_cfg.snow_ambient_color_rgb.0, w_cfg.snow_ambient_color_rgb.1, w_cfg.snow_ambient_color_rgb.2);
    let snow_night_amb_col = Vec3::new(snow_acc.night_ambient_color_rgb.0, snow_acc.night_ambient_color_rgb.1, snow_acc.night_ambient_color_rgb.2);
    amb_col = amb_col
        .lerp(rain_amb_col, day_rain_atm * 0.45)
        .lerp(snow_day_amb_col, day_snow_atm * 0.65)
        .lerp(snow_night_amb_col, night_snow_atm * 0.80);
    amb_bright *= 1.0 + (w_cfg.rain_ambient_brightness_mult - 1.0) * day_rain_atm;
    amb_bright *= 1.0 + (w_cfg.snow_ambient_brightness_mult - 1.0) * day_snow_atm;
    amb_bright *= 1.0 + (snow_acc.night_ambient_brightness_mult - 1.0) * night_snow_atm;
    if flash_alpha > 0.001 {
        amb_col = amb_col.lerp(flash_col, flash_alpha.min(1.0));
        amb_bright += w_cfg.lightning_flash_ambient_brightness * flash_alpha;
    }
    ambient.color = Color::srgb(amb_col.x, amb_col.y, amb_col.z);
    ambient.brightness = amb_bright;

    // تغییر مه اتمسفریک شب و روز + زمستان آفتابی شفاف و شب برفی روشن
    let day_fog_c = Vec3::new(dn.day_fog_color_rgb.0, dn.day_fog_color_rgb.1, dn.day_fog_color_rgb.2);
    let night_fog_c = Vec3::new(dn.night_fog_color_rgb.0, dn.night_fog_color_rgb.1, dn.night_fog_color_rgb.2);
    let mut fog_c = day_fog_c.lerp(night_fog_c, blend);
    let mut fog_start = dn.day_fog_start + (dn.night_fog_start - dn.day_fog_start) * blend;
    let mut fog_end = dn.day_fog_end + (dn.night_fog_end - dn.day_fog_end) * blend;

    let rain_fog_c = Vec3::new(w_cfg.rain_fog_color_rgb.0, w_cfg.rain_fog_color_rgb.1, w_cfg.rain_fog_color_rgb.2);
    let snow_day_fog_c = Vec3::new(w_cfg.snow_fog_color_rgb.0, w_cfg.snow_fog_color_rgb.1, w_cfg.snow_fog_color_rgb.2);
    let snow_night_fog_c = Vec3::new(snow_acc.night_fog_color_rgb.0, snow_acc.night_fog_color_rgb.1, snow_acc.night_fog_color_rgb.2);
    fog_c = fog_c
        .lerp(rain_fog_c, day_rain_atm * 0.55)
        .lerp(snow_day_fog_c, day_snow_atm * 0.72)
        .lerp(snow_night_fog_c, night_snow_atm * 0.82);
    fog_start *= 1.0 + (w_cfg.rain_fog_start_mult - 1.0) * day_rain_atm;
    fog_start *= 1.0 + (w_cfg.snow_fog_start_mult - 1.0) * day_snow_atm;
    fog_start *= 1.0 + (snow_acc.night_fog_start_mult - 1.0) * night_snow_atm;
    fog_end *= 1.0 + (w_cfg.rain_fog_end_mult - 1.0) * day_rain_atm;
    fog_end *= 1.0 + (w_cfg.snow_fog_end_mult - 1.0) * day_snow_atm;
    fog_end *= 1.0 + (snow_acc.night_fog_end_mult - 1.0) * night_snow_atm;
    if flash_alpha > 0.001 {
        fog_c = fog_c.lerp(flash_col, (flash_alpha * 0.45).min(0.65));
    }

    for mut fog in &mut q.fog_q {
        if render_state.is_dead {
            fog.color = Color::srgba(0.24, 0.25, 0.27, 1.0);
            fog.directional_light_color = Color::srgba(0.32, 0.33, 0.35, 0.35);
        } else {
            fog.color = Color::srgba(fog_c.x, fog_c.y, fog_c.z, 1.0);
            fog.directional_light_color = Color::srgba(
                1.0 - 0.65 * blend,
                0.92 - 0.35 * blend,
                0.78 + 0.18 * blend,
                0.45 - 0.20 * blend,
            );
        }
        fog.falloff = FogFalloff::Linear {
            start: fog_start,
            end: fog_end,
        };
    }

    // افکت پالس و تغییر رنگ آیکون خورشید / ماه بالای زمان بازی
    let pulse = 0.5 + 0.5 * (time.elapsed_secs() * 2.6).sin();
    let sun_bg = Vec3::new(1.0, 0.82, 0.22);
    let moon_bg = Vec3::new(0.76, 0.88, 1.0);
    let orb_c = sun_bg.lerp(moon_bg, blend);
    let sun_glow = Vec3::new(1.0, 0.92, 0.45);
    let moon_glow = Vec3::new(0.42, 0.72, 1.0);
    let glow_c = sun_glow.lerp(moon_glow, blend);

    if let Ok((mut bg, mut border)) = q.orb_q.single_mut() {
        bg.0 = Color::srgb(orb_c.x, orb_c.y, orb_c.z);
        *border = BorderColor::all(Color::srgba(glow_c.x, glow_c.y, glow_c.z, 0.55 + 0.40 * pulse));
    }
    if let Ok(mut cres_node) = q.crescent_q.single_mut() {
        let want_disp = if blend >= 0.45 { Display::Flex } else { Display::None };
        if cres_node.display != want_disp {
            cres_node.display = want_disp;
        }
    }
    if let Ok((mut txt, mut col)) = q.label_q.single_mut() {
        let want_str = if is_night { "NIGHT" } else { "DAY" };
        if txt.0 != want_str {
            txt.0 = want_str.to_string();
        }
        *col = if is_night {
            TextColor(Color::srgb(0.70, 0.86, 1.0))
        } else {
            TextColor(Color::srgb(1.0, 0.88, 0.48))
        };
    }
    if let Ok((mut w_txt, mut w_col)) = q.weather_label_q.single_mut() {
        let (want_w, c) = match cur_weather {
            WeatherKind::Clear => ("CLEAR", Color::srgb(0.86, 0.92, 0.98)),
            WeatherKind::Rainy => ("RAIN", Color::srgb(0.45, 0.82, 1.0)),
            WeatherKind::Snowy => ("SNOW", Color::srgb(0.88, 0.96, 1.0)),
        };
        if w_txt.0 != want_w {
            w_txt.0 = want_w.to_string();
        }
        *w_col = TextColor(c);
    }
}

fn update_top_match_hud_system(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    top_bar: Res<LatestTopBarState>,
    mut sig_cache: ResMut<TopBarPopulatedSignature>,
    mut root_q: Query<&mut Node, With<TopMatchHudRoot>>,
    mut clock_q: Query<&mut Text, (With<TopMatchClockText>, Without<TopDawnKillsText>, Without<TopDuskKillsText>)>,
    mut dawn_kills_q: Query<&mut Text, (With<TopDawnKillsText>, Without<TopMatchClockText>, Without<TopDuskKillsText>)>,
    mut dusk_kills_q: Query<&mut Text, (With<TopDuskKillsText>, Without<TopMatchClockText>, Without<TopDawnKillsText>)>,
    dawn_row_q: Query<(Entity, Option<&Children>), With<TopDawnPortraitsRow>>,
    dusk_row_q: Query<(Entity, Option<&Children>), With<TopDuskPortraitsRow>>,
    mut last_top_hud: Local<(Option<u32>, Option<u32>, Option<u32>)>,
) {
    let Ok(mut root_node) = root_q.single_mut() else {
        return;
    };
    if !match_flow.is_in_game() {
        if root_node.display != Display::None {
            root_node.display = Display::None;
        }
        return;
    }
    if root_node.display != Display::Flex {
        root_node.display = Display::Flex;
    }

    let total_secs = top_bar.match_elapsed_secs.max(0.0) as u32;
    if last_top_hud.0 != Some(total_secs) {
        last_top_hud.0 = Some(total_secs);
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        if let Ok(mut clock_txt) = clock_q.single_mut() {
            **clock_txt = format!("{:02}:{:02}", mins, secs);
        }
    }
    if last_top_hud.1 != Some(top_bar.dawn_total_kills) {
        last_top_hud.1 = Some(top_bar.dawn_total_kills);
        if let Ok(mut dk_txt) = dawn_kills_q.single_mut() {
            **dk_txt = format!("{}", top_bar.dawn_total_kills);
        }
    }
    if last_top_hud.2 != Some(top_bar.dusk_total_kills) {
        last_top_hud.2 = Some(top_bar.dusk_total_kills);
        if let Ok(mut ek_txt) = dusk_kills_q.single_mut() {
            **ek_txt = format!("{}", top_bar.dusk_total_kills);
        }
    }

    let new_sig: Vec<(usize, String, bool)> = top_bar
        .heroes
        .iter()
        .map(|h| {
            let hp_bucket = h.hp_ratio.map(|r| (r * 20.0).round() as i32).unwrap_or(-1);
            let resp_sec = if h.is_dead { h.respawn_remaining.ceil() as i32 } else { 0 };
            (h.slot_index, format!("{}_{}_{}_{}", h.hero_id, hp_bucket, resp_sec, h.is_disconnected), h.is_dead)
        })
        .collect();

    if sig_cache.0 == new_sig {
        return;
    }
    sig_cache.0 = new_sig;

    if let Ok((dawn_ent, children_opt)) = dawn_row_q.single() {
        if let Some(children) = children_opt {
            for child in children.iter() {
                safe_despawn(&mut commands, child);
            }
        }
        commands.entity(dawn_ent).with_children(|parent| {
            for h in top_bar.heroes.iter().filter(|h| h.team == TeamId::Dawn) {
                spawn_portrait_card(parent, &asset_server, h);
            }
        });
    }

    if let Ok((dusk_ent, children_opt)) = dusk_row_q.single() {
        if let Some(children) = children_opt {
            for child in children.iter() {
                safe_despawn(&mut commands, child);
            }
        }
        commands.entity(dusk_ent).with_children(|parent| {
            for h in top_bar.heroes.iter().filter(|h| h.team == TeamId::Dusk) {
                spawn_portrait_card(parent, &asset_server, h);
            }
        });
    }
}


// -----------------------------------------------------------------------------
// سیستم پاپ‌آپ سکه گلد / علامت تعجب دیناید + افکت صفحه سیاه‌وسفید هنگام مرگ
// -----------------------------------------------------------------------------

fn spawn_hero_kill_feed_ui(commands: &mut Commands) {
    commands.spawn((
        HeroKillFeedRoot,
        Pickable::IGNORE,
        GlobalZIndex(185),
        Node {
            position_type: PositionType::Absolute,
            left: px(16.0),
            bottom: px(275.0),
            width: Val::Auto,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexStart,
            row_gap: px(6.0),
            display: Display::None,
            ..default()
        },
    ));
}

fn kill_feed_team_color(team: TeamId) -> Color {
    match team {
        TeamId::Dawn => Color::srgb(0.24, 0.94, 0.66),
        TeamId::Dusk => Color::srgb(0.98, 0.40, 0.38),
        TeamId::Neutral => Color::srgb(0.86, 0.86, 0.90),
    }
}

fn update_hero_kill_feed_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    match_flow: Res<ClientMatchFlow>,
    mut feed: ResMut<LatestHeroKillFeed>,
    mut root_q: Query<(Entity, &mut Node, Option<&Children>), With<HeroKillFeedRoot>>,
    mut last_sig: Local<Vec<(String, String, usize)>>,
) {
    let Ok((root_ent, mut root_node, children_opt)) = root_q.single_mut() else {
        return;
    };
    if !match_flow.is_in_game() {
        if !feed.0.is_empty() {
            feed.0.clear();
        }
        root_node.display = Display::None;
        return;
    }

    let dt = time.delta_secs();
    for item in &mut feed.0 {
        item.timer = (item.timer - dt).max(0.0);
    }
    feed.0.retain(|item| item.timer > 0.0);

    if feed.0.is_empty() {
        if !last_sig.is_empty() {
            last_sig.clear();
            if let Some(ch) = children_opt {
                for c in ch.iter() {
                    safe_despawn(&mut commands, c);
                }
            }
        }
        root_node.display = Display::None;
        return;
    }
    root_node.display = Display::Flex;

    let new_sig: Vec<(String, String, usize)> = feed
        .0
        .iter()
        .map(|it| (it.killer_name.clone(), it.victim_name.clone(), it.rewards.len()))
        .collect();
    if *last_sig == new_sig {
        return;
    }
    *last_sig = new_sig;

    if let Some(ch) = children_opt {
        for c in ch.iter() {
            safe_despawn(&mut commands, c);
        }
    }

    commands.entity(root_ent).with_children(|parent| {
        for item in &feed.0 {
            let k_col = kill_feed_team_color(item.killer_team);
            let v_col = kill_feed_team_color(item.victim_team);
            parent
                .spawn((
                    Pickable::IGNORE,
                    Node {
                        padding: UiRect::axes(px(8.0), px(5.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4.0),
                        border: UiRect::left(px(3.0)),
                        border_radius: BorderRadius::all(px(5.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.03, 0.06, 0.09, 0.86)),
                    BorderColor::all(k_col),
                ))
                .with_children(|card| {
                    let hero_portrait_path = |hid: &str| -> Option<String> {
                        config
                            .heroes
                            .iter()
                            .find(|h| h.id == hid)
                            .map(|h| h.portrait_path.clone())
                    };
                    let spawn_mini_portrait = |p: &mut ChildSpawnerCommands, path: String, size: f32, border_col: Color| {
                        p.spawn((
                            Pickable::IGNORE,
                            Node {
                                width: px(size),
                                height: px(size),
                                flex_shrink: 0.0,
                                border: UiRect::all(px(1.5)),
                                border_radius: BorderRadius::all(px(4.0)),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            BorderColor::all(border_col),
                            BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.95)),
                        ))
                        .with_children(|frame| {
                            frame.spawn((
                                Pickable::IGNORE,
                                ImageNode::new(asset_server.load(path)),
                                Node {
                                    width: percent(100),
                                    height: percent(100),
                                    ..default()
                                },
                            ));
                        });
                    };
                    // آیکون مینیمال سکه طلا و الماس XP بدون نوشته اضافه
                    let spawn_gold_xp_icons = |p: &mut ChildSpawnerCommands, gold: u32, xp: u32, font_sz: f32| {
                        p.spawn((
                            Pickable::IGNORE,
                            Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(6.0),
                                margin: UiRect::left(px(4.0)),
                                ..default()
                            },
                        ))
                        .with_children(|gx| {
                            // آیکون سکه طلا
                            gx.spawn((
                                Pickable::IGNORE,
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: px(3.0),
                                    ..default()
                                },
                            ))
                            .with_children(|g| {
                                g.spawn((
                                    Pickable::IGNORE,
                                    Node {
                                        width: px(8.0),
                                        height: px(8.0),
                                        border_radius: BorderRadius::MAX,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(1.0, 0.82, 0.18)),
                                ));
                                g.spawn((
                                    Text::new(format!("+{}", gold)),
                                    TextFont { font_size: FontSize::Px(font_sz), ..default() },
                                    TextColor(Color::srgb(1.0, 0.86, 0.34)),
                                ));
                            });
                            // آیکون XP (مربع چرخیده / کریستال آبی-بنفش)
                            gx.spawn((
                                Pickable::IGNORE,
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: px(3.0),
                                    ..default()
                                },
                            ))
                            .with_children(|x| {
                                x.spawn((
                                    Pickable::IGNORE,
                                    Node {
                                        width: px(7.0),
                                        height: px(7.0),
                                        border_radius: BorderRadius::all(px(2.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(0.42, 0.80, 1.0)),
                                ));
                                x.spawn((
                                    Text::new(format!("+{}", xp)),
                                    TextFont { font_size: FontSize::Px(font_sz), ..default() },
                                    TextColor(Color::srgb(0.62, 0.88, 1.0)),
                                ));
                            });
                        });
                    };

                    let killer_reward = item.rewards.iter().find(|r| r.is_killer);
                    let assisters: Vec<&HeroKillRewardEntry> = item
                        .rewards
                        .iter()
                        .filter(|r| !r.is_killer)
                        .collect();

                    // ردیف اصلی: فقط عکس کشنده -> عکس قربانی + آیکون سکه و XP (بدون اسم هیروها)
                    card.spawn((
                        Pickable::IGNORE,
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(6.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        if let Some(ref k_hid) = item.killer_hero_id {
                            if let Some(kp) = hero_portrait_path(k_hid) {
                                spawn_mini_portrait(row, kp, 26.0, k_col);
                            }
                        } else {
                            // کشته شدن توسط تاور/کریپ: فقط یک نقطه رنگی تیم
                            row.spawn((
                                Pickable::IGNORE,
                                Node {
                                    width: px(16.0),
                                    height: px(16.0),
                                    border_radius: BorderRadius::all(px(4.0)),
                                    ..default()
                                },
                                BackgroundColor(k_col),
                            ));
                        }
                        row.spawn((
                            Text::new(">"),
                            TextFont { font_size: FontSize::Px(13.0), ..default() },
                            TextColor(Color::srgb(0.95, 0.38, 0.36)),
                        ));
                        if let Some(vp) = hero_portrait_path(&item.victim_hero_id) {
                            spawn_mini_portrait(row, vp, 26.0, v_col);
                        }
                        if let Some(kr) = killer_reward {
                            spawn_gold_xp_icons(row, kr.gold, kr.xp, 10.5);
                        }
                    });

                    // ردیف مینیمال مشارکت‌کنندگان: فقط عکس کوچک هر هیرو + آیکون سکه و XP
                    if !assisters.is_empty() {
                        card.spawn((
                            Pickable::IGNORE,
                            Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(4.0),
                                ..default()
                            },
                        ))
                        .with_children(|arow| {
                            arow.spawn((
                                Text::new("+"),
                                TextFont { font_size: FontSize::Px(11.0), ..default() },
                                TextColor(Color::srgb(0.68, 0.78, 0.88)),
                            ));
                            for a in &assisters {
                                if let Some(ap) = hero_portrait_path(&a.hero_id) {
                                    spawn_mini_portrait(arow, ap, 19.0, k_col.with_alpha(0.85));
                                }
                            }
                            if let Some(first_a) = assisters.first() {
                                spawn_gold_xp_icons(arow, first_a.gold, first_a.xp, 9.5);
                            }
                        });
                    }
                });
        }
    });
}

#[derive(Component)]
struct FloatingWorldPopup {
    world_pos: Vec3,
    timer: Timer,
}

#[derive(Component)]
struct DeathScreenOverlay;

#[derive(Component)]
struct DeathScreenCountdownText;

fn spawn_death_screen_overlay(commands: &mut Commands) {
    commands
        .spawn((
            DeathScreenOverlay,
            Pickable::IGNORE,
            GlobalZIndex(140),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::top(px(88.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.08, 0.09, 0.11, 0.60)),
        ))
        .with_children(|root| {
            root.spawn((
                Pickable::IGNORE,
                Node {
                    padding: UiRect::axes(px(22.0), px(10.0)),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(8.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.85, 0.24, 0.22, 0.85)),
                BackgroundColor(Color::srgba(0.06, 0.06, 0.08, 0.88)),
            ))
            .with_children(|badge| {
                badge.spawn((
                    DeathScreenCountdownText,
                    Text::new("YOU ARE DEAD - RESPAWNING IN 12s"),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.35, 0.32)),
                ));
            });
        });
}

fn floating_world_popup_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut popup_q: Query<(Entity, &mut FloatingWorldPopup, &mut Node, &mut Visibility)>,
) {
    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };
    let rise_px = config.fx.floating_popup_rise_px;

    for (ent, mut popup, mut node, mut vis) in &mut popup_q {
        popup.timer.tick(time.delta());
        if popup.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let frac = popup.timer.fraction();
        if let Ok(sp) = camera.world_to_viewport(cam_gtf, popup.world_pos) {
            *vis = Visibility::Visible;
            node.left = px(sp.x - 16.0);
            node.top = px(sp.y - 16.0 - frac * rise_px);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

fn death_screen_overlay_system(
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    hero_hud: Res<LatestHeroSnapshot>,
    mut overlay_q: Query<&mut Node, With<DeathScreenOverlay>>,
    mut txt_q: Query<&mut Text, With<DeathScreenCountdownText>>,
) {
    let is_dead_in_game = match_flow.is_in_game() && render_state.is_dead;

    if let Ok(mut node) = overlay_q.single_mut() {
        node.display = if is_dead_in_game {
            Display::Flex
        } else {
            Display::None
        };
    }

    if is_dead_in_game {
        if let Ok(mut txt) = txt_q.single_mut() {
            let secs = hero_hud.0.respawn_remaining.ceil() as u32;
            **txt = format!("YOU ARE DEAD  |  RESPAWNING IN {}s", secs);
        }
    }


}


// -----------------------------------------------------------------------------
// سیستم تاورهای دولول (Rigged Bones: table_4 + gun_0 + MuzzleLeft/Right + Recoil + نوار سلامتی)
// -----------------------------------------------------------------------------

#[derive(Component)]
struct TurretVisualRoot {
    index: usize,
    is_dead: bool,
    is_highlighted: bool,
}

#[derive(Component)]
struct TurretRigBound;

#[derive(Component)]
struct TurretYawBone {
    turret_index: usize,
    base_quat: Quat,
}

#[derive(Component)]
struct TurretGunBone {
    turret_index: usize,
    base_quat: Quat,
    base_pos: Vec3,
    current_recoil: f32,
    recoil_jitter_z: f32,
}

#[derive(Component)]
struct TurretMuzzlePoint {
    turret_index: usize,
    is_left: bool,
}

#[derive(Component)]
struct TurretSavedMaterial(Handle<StandardMaterial>);

#[derive(Component)]
struct OverheadTurretBarRoot {
    turret_index: usize,
}

#[derive(Component)]
struct OverheadTurretHpFill {
    turret_index: usize,
}

#[derive(Component)]
#[allow(dead_code)]
struct OverheadTurretShieldBadge {
    turret_index: usize,
}

#[derive(Resource)]
struct TurretGltfHandles {
    dawn: Handle<Gltf>,
    dusk: Handle<Gltf>,
}

#[derive(Resource)]
struct TurretAnimationAssets {
    dawn_graph: Handle<AnimationGraph>,
    dawn_idle: Option<AnimationNodeIndex>,
    dusk_graph: Handle<AnimationGraph>,
    dusk_idle: Option<AnimationNodeIndex>,
}

#[derive(Component)]
#[allow(dead_code)]
struct TurretAnimPlayer {
    turret_index: usize,
    playing_idle: bool,
}

#[derive(SystemParam)]
struct TurretRigQueries<'w, 's> {
    children_query: Query<'w, 's, &'static Children>,
    names_query: Query<'w, 's, &'static Name>,
    parents_query: Query<'w, 's, &'static ChildOf>,
    global_tfs: Query<'w, 's, &'static GlobalTransform>,
    anim_players: Query<'w, 's, (&'static mut AnimationPlayer, Option<&'static mut AnimationTransitions>, Option<&'static mut TurretAnimPlayer>)>,
    turret_gltf_handles: Option<Res<'w, TurretGltfHandles>>,
    gltf_assets: Res<'w, Assets<Gltf>>,
    animation_graphs: ResMut<'w, Assets<AnimationGraph>>,
    turret_anim_assets: Option<Res<'w, TurretAnimationAssets>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_turrets_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    latest_turrets: Res<LatestTurrets>,
    mut rig: TurretRigQueries,
    mut root_q: Query<(Entity, &mut TurretVisualRoot, Option<&TurretRigBound>)>,
    mut bone_tf_q: Query<&mut Transform>,
    mut yaw_q: Query<(Entity, &TurretYawBone)>,
    mut gun_q: Query<(Entity, &mut TurretGunBone)>,
    mut mat_mesh_q: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&TurretSavedMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // ساخت گراف انیمیشن Idle برای تاورهای Dawn و Dusk
    if rig.turret_anim_assets.is_none() {
        if let Some(ref handles) = rig.turret_gltf_handles {
            if let (Some(dawn_gltf), Some(dusk_gltf)) = (
                rig.gltf_assets.get(&handles.dawn),
                rig.gltf_assets.get(&handles.dusk),
            ) {
                let build_idle_graph = |gltf: &Gltf, graphs: &mut Assets<AnimationGraph>| {
                    let mut graph = AnimationGraph::new();
                    let mut exact_node = None;
                    let mut fallback_node = None;
                    let mut all_names: Vec<String> = Vec::new();
                    for (name, clip_h) in &gltf.named_animations {
                        all_names.push(name.to_string());
                        let idx = graph.add_clip(clip_h.clone(), 1.0, graph.root);
                        if name.as_ref() == config.fx.turret_idle_anim {
                            exact_node = Some(idx);
                        } else if fallback_node.is_none()
                            && name.eq_ignore_ascii_case(&config.fx.turret_idle_anim)
                        {
                            fallback_node = Some(idx);
                        }
                    }
                    if exact_node.is_none() && fallback_node.is_none() {
                        if let Some((_n, clip_h)) = gltf.named_animations.iter().next() {
                            fallback_node = Some(graph.add_clip(clip_h.clone(), 1.0, graph.root));
                        }
                    }
                    info!("Turret GLB animations: {:?} (selected: {})", all_names, config.fx.turret_idle_anim);
                    (graphs.add(graph), exact_node.or(fallback_node))
                };
                let (dawn_graph, dawn_idle) = build_idle_graph(dawn_gltf, &mut rig.animation_graphs);
                let (dusk_graph, dusk_idle) = build_idle_graph(dusk_gltf, &mut rig.animation_graphs);
                commands.insert_resource(TurretAnimationAssets {
                    dawn_graph,
                    dawn_idle,
                    dusk_graph,
                    dusk_idle,
                });
            }
        }
    }
    if !match_flow.is_in_game() {
        return;
    }

    let dt = time.delta_secs();
    let aim_slerp = (config.fx.turret_aim_slerp_speed * dt).clamp(0.0, 1.0);
    let recoil_recover = (config.fx.turret_recoil_recover_speed * dt).clamp(0.0, 1.0);
    let m_left = config.fx.turret_muzzle_left_offset;
    let m_right = config.fx.turret_muzzle_right_offset;

    for (root_ent, mut root_comp, bound_opt) in &mut root_q {
        let Some(ts) = latest_turrets.0.get(root_comp.index) else {
            continue;
        };

        // ۱. حذف کامل تاور نابودشده از صحنه بازی
        if ts.is_dead {
            root_comp.is_dead = true;
            safe_despawn(&mut commands, root_ent);
            continue;
        }

        // ۲. اتصال گراف انیمیشن Idle و استخوان‌های table_4 و gun_0
        if let Some(ref anim_assets) = rig.turret_anim_assets {
            let (g_handle, idle_opt) = if ts.team == TeamId::Dawn {
                (&anim_assets.dawn_graph, anim_assets.dawn_idle)
            } else {
                (&anim_assets.dusk_graph, anim_assets.dusk_idle)
            };
            for desc in rig.children_query.iter_descendants(root_ent) {
                if let Ok((mut ap, trans_opt, tap_opt)) = rig.anim_players.get_mut(desc) {
                    if tap_opt.is_none() {
                        let mut trans = AnimationTransitions::new();
                        if let Some(idle_node) = idle_opt {
                            trans.play(&mut ap, idle_node, Duration::ZERO).repeat();
                        }
                        commands.entity(desc).insert((
                            AnimationGraphHandle(g_handle.clone()),
                            trans,
                            TurretAnimPlayer {
                                turret_index: root_comp.index,
                                playing_idle: true,
                            },
                        ));
                    } else if let (Some(mut trans), Some(mut tap)) = (trans_opt, tap_opt) {
                        let should_idle = ts.aim_target_pos.is_none();
                        if should_idle && !tap.playing_idle {
                            if let Some(idle_node) = idle_opt {
                                trans.play(&mut ap, idle_node, Duration::from_millis(180)).repeat();
                            }
                            tap.playing_idle = true;
                        } else if !should_idle && tap.playing_idle {
                            ap.stop_all();
                            tap.playing_idle = false;
                        }
                    }
                }
            }
        }

        if bound_opt.is_none() {
            let mut found_yaw = false;
            let mut found_gun = false;
            for desc in rig.children_query.iter_descendants(root_ent) {
                let Ok(name) = rig.names_query.get(desc) else {
                    continue;
                };
                if name.as_str() == "table_4" {
                    if let Ok(tf) = bone_tf_q.get(desc) {
                        commands.entity(desc).insert(TurretYawBone {
                            turret_index: root_comp.index,
                            base_quat: tf.rotation,
                        });
                        found_yaw = true;
                    }
                } else if name.as_str() == "gun_0" {
                    if let Ok(tf) = bone_tf_q.get(desc) {
                        commands
                            .entity(desc)
                            .insert(TurretGunBone {
                                turret_index: root_comp.index,
                                base_quat: tf.rotation,
                                base_pos: tf.translation,
                                current_recoil: 0.0,
                                recoil_jitter_z: 0.0,
                            })
                            .with_children(|gun_children| {
                                gun_children.spawn((
                                    TurretMuzzlePoint {
                                        turret_index: root_comp.index,
                                        is_left: true,
                                    },
                                    Transform::from_xyz(m_left.0, m_left.1, m_left.2),
                                    Visibility::Visible,
                                ));
                                gun_children.spawn((
                                    TurretMuzzlePoint {
                                        turret_index: root_comp.index,
                                        is_left: false,
                                    },
                                    Transform::from_xyz(m_right.0, m_right.1, m_right.2),
                                    Visibility::Visible,
                                ));
                            });
                        found_gun = true;
                    }
                }
            }
            if found_yaw && found_gun {
                commands.entity(root_ent).insert(TurretRigBound);
            }
        }

        // ۳. هایلایت قرمز هنگام قرار گرفتن نشانه‌گر موس روی تاور دشمن
        let should_highlight = !ts.is_dead && render_state.hovered_turret_index == Some(root_comp.index);
        if root_comp.is_highlighted != should_highlight {
            let tint = config.fx.turret_hovered_tint_emissive_rgb;
            let mut apply_tint = |ent: Entity| {
                let Ok((mut mat_comp, saved_opt)) = mat_mesh_q.get_mut(ent) else {
                    return;
                };
                if should_highlight {
                    if saved_opt.is_none() {
                        let orig_h = mat_comp.0.clone();
                        if let Some(mut cloned) = materials.get(&orig_h).cloned() {
                            cloned.emissive = LinearRgba::new(tint.0, tint.1, tint.2, 1.0);
                            cloned.base_color = cloned.base_color.mix(&Color::srgb(1.0, 0.35, 0.30), 0.30);
                            mat_comp.0 = materials.add(cloned);
                            commands.entity(ent).insert(TurretSavedMaterial(orig_h));
                        }
                    }
                } else if let Some(saved) = saved_opt {
                    mat_comp.0 = saved.0.clone();
                    commands.entity(ent).remove::<TurretSavedMaterial>();
                }
            };
            apply_tint(root_ent);
            for desc in rig.children_query.iter_descendants(root_ent) {
                apply_tint(desc);
            }
            root_comp.is_highlighted = should_highlight;
        }
    }

    // ۴. چرخش افقی دیسک (table_4) فقط در زمان هدف‌گیری تا انیمیشن Idle آزادانه اجرا شود
    for (yaw_ent, yaw_bone) in &mut yaw_q {
        let Some(ts) = latest_turrets.0.get(yaw_bone.turret_index) else {
            continue;
        };
        if ts.is_dead {
            continue;
        }
        let Some(target_pos) = ts.aim_target_pos else {
            continue;
        };
        let table_world_pos = rig
            .global_tfs
            .get(yaw_ent)
            .map(|g| g.translation())
            .unwrap_or(Vec3::ZERO);
        let dx = target_pos.x - table_world_pos.x;
        let dz = target_pos.z - table_world_pos.z;

        let parent_world_rot = rig
            .parents_query
            .get(yaw_ent)
            .ok()
            .and_then(|c| rig.global_tfs.get(c.parent()).ok())
            .map(|g| g.to_scale_rotation_translation().1)
            .unwrap_or(Quat::IDENTITY);
        let local_dir = parent_world_rot.inverse() * Vec3::new(dx, 0.0, dz);
        let yaw_angle = (-local_dir.z).atan2(local_dir.x) + config.fx.turret_yaw_offset_rad;
        let local_vertical_axis = (parent_world_rot.inverse() * Vec3::Y).normalize_or_zero();
        let target_rot = if local_vertical_axis.length_squared() > 0.0001 {
            Quat::from_axis_angle(local_vertical_axis, yaw_angle) * yaw_bone.base_quat
        } else {
            yaw_bone.base_quat
        };

        if let Ok(mut tf) = bone_tf_q.get_mut(yaw_ent) {
            tf.rotation = tf.rotation.slerp(target_rot, aim_slerp);
        }
    }

    // ۵. چرخش عمودی لوله (gun_0) و لگد (Recoil) فقط در زمان هدف‌گیری
    for (gun_ent, mut gun_bone) in &mut gun_q {
        let Some(ts) = latest_turrets.0.get(gun_bone.turret_index) else {
            continue;
        };
        if ts.is_dead {
            continue;
        }
        gun_bone.current_recoil = gun_bone.current_recoil.lerp(0.0, recoil_recover);
        gun_bone.recoil_jitter_z = gun_bone.recoil_jitter_z.lerp(0.0, recoil_recover);

        let Some(target_pos) = ts.aim_target_pos else {
            if gun_bone.current_recoil > 0.01 {
                if let Ok(mut tf) = bone_tf_q.get_mut(gun_ent) {
                    tf.translation.y = gun_bone.base_pos.y - gun_bone.current_recoil;
                }
            }
            continue;
        };

        let gun_world_pos = rig
            .global_tfs
            .get(gun_ent)
            .map(|g| g.translation())
            .unwrap_or(Vec3::ZERO);
        let dx = target_pos.x - gun_world_pos.x;
        let dy = target_pos.y - gun_world_pos.y;
        let dz = target_pos.z - gun_world_pos.z;
        let pitch_angle = dy.atan2(dx.hypot(dz));
        let target_rot =
            gun_bone.base_quat * Quat::from_axis_angle(Vec3::Z, pitch_angle + gun_bone.recoil_jitter_z);

        if let Ok(mut tf) = bone_tf_q.get_mut(gun_ent) {
            tf.rotation = tf.rotation.slerp(target_rot, aim_slerp);
            tf.translation.y = gun_bone.base_pos.y - gun_bone.current_recoil;
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_overhead_turret_bars_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    latest_turrets: Res<LatestTurrets>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bar_root_q: Query<(Entity, &OverheadTurretBarRoot, &mut Node, &mut BorderColor)>,
    mut bar_fill_q: Query<
        (&OverheadTurretHpFill, &mut Node, &mut BackgroundColor),
        Without<OverheadTurretBarRoot>,
    >,
    shield_q: Query<&OverheadTurretShieldBadge>,
) {
    if !match_flow.is_in_game() {
        for (_, _, mut node, _) in &mut bar_root_q {
            node.display = Display::None;
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };
    let my_team = hero_hud.0.team;

    for ts in &latest_turrets.0 {
        let mut found_ent = None;
        for (ent, root, _, _) in &bar_root_q {
            if root.turret_index == ts.index {
                found_ent = Some(ent);
                break;
            }
        }
        if found_ent.is_none() && !ts.is_dead {
            let tidx = ts.index;
            commands
                .spawn((
                    OverheadTurretBarRoot { turret_index: tidx },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(96.0),
                        height: px(9.5),
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::all(px(3.0)),
                        overflow: Overflow::clip(),
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.10, 0.12, 0.16, 0.9)),
                    BackgroundColor(Color::srgba(0.06, 0.07, 0.10, 0.85)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        OverheadTurretHpFill { turret_index: tidx },
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.16, 0.82, 0.36)),
                    ));
                });
        }
    }
    let _ = shield_q.iter().count();

    for (_, root, mut node, mut border) in &mut bar_root_q {
        let Some(ts) = latest_turrets.0.get(root.turret_index) else {
            node.display = Display::None;
            continue;
        };
        if ts.is_dead {
            node.display = Display::None;
            continue;
        }
        let t_def = &config.map.turrets[ts.index];
        let scaled_h = t_def.height * t_def.model_transform.scale_vec().y;
        let world_head = t_def.model_transform.location_vec() + Vec3::Y * (scaled_h.max(3.5) + 1.2);
        if let Ok(sp) = camera.world_to_viewport(cam_gtf, world_head) {
            node.display = Display::Flex;
            node.left = px(sp.x - 48.0);
            node.top = px(sp.y - 16.0);
            *border = if ts.is_invulnerable {
                BorderColor::all(Color::srgb(0.45, 0.78, 1.0))
            } else {
                BorderColor::all(Color::srgba(0.08, 0.10, 0.14, 0.92))
            };
        } else {
            node.display = Display::None;
        }
    }

    for (fill, mut fnode, mut fbg) in &mut bar_fill_q {
        if let Some(ts) = latest_turrets.0.get(fill.turret_index) {
            let pct = ((ts.hp / ts.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0);
            fnode.width = percent(pct);
            *fbg = if ts.team == my_team {
                Color::srgb(0.16, 0.82, 0.36).into()
            } else {
                Color::srgb(0.92, 0.22, 0.20).into()
            };
        }
    }
}

// -----------------------------------------------------------------------------
// سیستم باراکس‌ها (هایلایت دشمن + حذف پس از تخریب + نوار سلامتی بالای ساختمان)
// -----------------------------------------------------------------------------

#[derive(Component)]
struct BarracksVisualRoot {
    index: usize,
    is_dead: bool,
    is_highlighted: bool,
}

#[derive(Component)]
struct BarracksSavedMaterial(Handle<StandardMaterial>);

#[derive(Component)]
struct OverheadBarracksBarRoot {
    barracks_index: usize,
}

#[derive(Component)]
struct OverheadBarracksHpFill {
    barracks_index: usize,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_barracks_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    latest_barracks: Res<LatestBarracks>,
    children_query: Query<&Children>,
    mut root_q: Query<(Entity, &mut BarracksVisualRoot)>,
    mut mat_mesh_q: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&BarracksSavedMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !match_flow.is_in_game() {
        return;
    }

    for (root_ent, mut root_comp) in &mut root_q {
        let Some(bs) = latest_barracks.0.get(root_comp.index) else {
            continue;
        };
        if bs.is_dead {
            root_comp.is_dead = true;
            safe_despawn(&mut commands, root_ent);
            continue;
        }

        let should_highlight = !bs.is_dead && render_state.hovered_barracks_index == Some(root_comp.index);
        if root_comp.is_highlighted != should_highlight {
            let tint = config.fx.turret_hovered_tint_emissive_rgb;
            let mut apply_tint = |ent: Entity| {
                let Ok((mut mat_comp, saved_opt)) = mat_mesh_q.get_mut(ent) else {
                    return;
                };
                if should_highlight {
                    if saved_opt.is_none() {
                        let orig_h = mat_comp.0.clone();
                        if let Some(mut cloned) = materials.get(&orig_h).cloned() {
                            cloned.emissive = LinearRgba::new(tint.0, tint.1, tint.2, 1.0);
                            cloned.base_color = cloned.base_color.mix(&Color::srgb(1.0, 0.35, 0.30), 0.30);
                            mat_comp.0 = materials.add(cloned);
                            commands.entity(ent).insert(BarracksSavedMaterial(orig_h));
                        }
                    }
                } else if let Some(saved) = saved_opt {
                    mat_comp.0 = saved.0.clone();
                    commands.entity(ent).remove::<BarracksSavedMaterial>();
                }
            };
            apply_tint(root_ent);
            for desc in children_query.iter_descendants(root_ent) {
                apply_tint(desc);
            }
            root_comp.is_highlighted = should_highlight;
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_overhead_barracks_bars_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    latest_barracks: Res<LatestBarracks>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bar_root_q: Query<(Entity, &OverheadBarracksBarRoot, &mut Node, &mut BorderColor)>,
    mut bar_fill_q: Query<
        (&OverheadBarracksHpFill, &mut Node, &mut BackgroundColor),
        Without<OverheadBarracksBarRoot>,
    >,
) {
    if !match_flow.is_in_game() {
        for (_, _, mut node, _) in &mut bar_root_q {
            node.display = Display::None;
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };
    let my_team = hero_hud.0.team;

    for bs in &latest_barracks.0 {
        let mut found_ent = None;
        for (ent, root, _, _) in &bar_root_q {
            if root.barracks_index == bs.index {
                found_ent = Some(ent);
                break;
            }
        }
        if found_ent.is_none() && !bs.is_dead {
            let bidx = bs.index;
            commands
                .spawn((
                    OverheadBarracksBarRoot { barracks_index: bidx },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(92.0),
                        height: px(9.0),
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::all(px(3.0)),
                        overflow: Overflow::clip(),
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.10, 0.12, 0.16, 0.9)),
                    BackgroundColor(Color::srgba(0.06, 0.07, 0.10, 0.85)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        OverheadBarracksHpFill { barracks_index: bidx },
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.16, 0.82, 0.36)),
                    ));
                });
        }
    }

    for (_, root, mut node, mut border) in &mut bar_root_q {
        let Some(bs) = latest_barracks.0.get(root.barracks_index) else {
            node.display = Display::None;
            continue;
        };
        if bs.is_dead {
            node.display = Display::None;
            continue;
        }
        let b_def = &config.map.barracks[bs.index];
        let scaled_h = b_def.size.1 * b_def.model_transform.scale_vec().y;
        let world_head = b_def.model_transform.location_vec() + Vec3::Y * (scaled_h + 1.4);
        if let Ok(sp) = camera.world_to_viewport(cam_gtf, world_head) {
            node.display = Display::Flex;
            node.left = px(sp.x - 46.0);
            node.top = px(sp.y - 16.0);
            *border = if bs.is_invulnerable {
                BorderColor::all(Color::srgb(0.45, 0.78, 1.0))
            } else {
                BorderColor::all(Color::srgba(0.08, 0.10, 0.14, 0.92))
            };
        } else {
            node.display = Display::None;
        }
    }

    for (fill, mut fnode, mut fbg) in &mut bar_fill_q {
        if let Some(bs) = latest_barracks.0.get(fill.barracks_index) {
            let pct = ((bs.hp / bs.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0);
            fnode.width = percent(pct);
            *fbg = if bs.team == my_team {
                Color::srgb(0.16, 0.82, 0.36).into()
            } else {
                Color::srgb(0.92, 0.22, 0.20).into()
            };
        }
    }
}


// -----------------------------------------------------------------------------
// سیستم ساختمان اصلی (Ancient) و صفحه افکت‌پرداز پایان بازی (Victory / Defeat)
// -----------------------------------------------------------------------------

#[derive(Component)]
struct AncientVisualRoot {
    index: usize,
    is_dead: bool,
    is_highlighted: bool,
}

#[derive(Component)]
struct AncientSavedMaterial(Handle<StandardMaterial>);

#[derive(Component)]
struct OverheadAncientBarRoot {
    ancient_index: usize,
}

#[derive(Component)]
struct OverheadAncientHpFill {
    ancient_index: usize,
}

#[derive(Component)]
struct EndOfMatchOverlayRoot;

#[derive(Component)]
struct EndOfMatchBannerCard;

#[derive(Component)]
struct EndOfMatchTitleText;

#[derive(Component)]
struct EndOfMatchSubtitleText;

#[derive(Component)]
struct EndOfMatchStatsText;

fn spawn_end_of_match_overlay(commands: &mut Commands) {
    commands
        .spawn((
            EndOfMatchOverlayRoot,
            Pickable::IGNORE,
            GlobalZIndex(250),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.72)),
        ))
        .with_children(|root| {
            root.spawn((
                EndOfMatchBannerCard,
                Pickable::IGNORE,
                Node {
                    width: px(540.0),
                    padding: UiRect::all(px(32.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(14.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(16.0)),
                    ..default()
                },
                BorderColor::all(Color::srgb(0.95, 0.80, 0.25)),
                BackgroundColor(Color::srgba(0.05, 0.08, 0.12, 0.94)),
            ))
            .with_children(|card| {
                card.spawn((
                    EndOfMatchTitleText,
                    Text::new("VICTORY"),
                    TextFont {
                        font_size: FontSize::Px(54.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.25, 0.98, 0.65)),
                ));
                card.spawn((
                    EndOfMatchSubtitleText,
                    Text::new("TEAM DAWN VICTORY"),
                    TextFont {
                        font_size: FontSize::Px(20.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.92, 0.95, 1.0)),
                ));
                card.spawn((
                    EndOfMatchStatsText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.80, 0.86, 0.92)),
                ));
            });
        });
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_ancients_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    latest_ancients: Res<LatestAncients>,
    children_query: Query<&Children>,
    mut root_q: Query<(Entity, &mut AncientVisualRoot)>,
    mut mat_mesh_q: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&AncientSavedMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !match_flow.is_in_game() {
        return;
    }

    for (root_ent, mut root_comp) in &mut root_q {
        let Some(asnap) = latest_ancients.0.get(root_comp.index) else {
            continue;
        };
        if asnap.is_dead {
            root_comp.is_dead = true;
            safe_despawn(&mut commands, root_ent);
            continue;
        }

        let should_highlight = !asnap.is_dead && render_state.hovered_ancient_index == Some(root_comp.index);
        if root_comp.is_highlighted != should_highlight {
            let tint = config.fx.turret_hovered_tint_emissive_rgb;
            let mut apply_tint = |ent: Entity| {
                let Ok((mut mat_comp, saved_opt)) = mat_mesh_q.get_mut(ent) else {
                    return;
                };
                if should_highlight {
                    if saved_opt.is_none() {
                        let orig_h = mat_comp.0.clone();
                        if let Some(mut cloned) = materials.get(&orig_h).cloned() {
                            cloned.emissive = LinearRgba::new(tint.0, tint.1, tint.2, 1.0);
                            cloned.base_color = cloned.base_color.mix(&Color::srgb(1.0, 0.35, 0.30), 0.30);
                            mat_comp.0 = materials.add(cloned);
                            commands.entity(ent).insert(AncientSavedMaterial(orig_h));
                        }
                    }
                } else if let Some(saved) = saved_opt {
                    mat_comp.0 = saved.0.clone();
                    commands.entity(ent).remove::<AncientSavedMaterial>();
                }
            };
            apply_tint(root_ent);
            for desc in children_query.iter_descendants(root_ent) {
                apply_tint(desc);
            }
            root_comp.is_highlighted = should_highlight;
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_overhead_ancients_bars_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    latest_ancients: Res<LatestAncients>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bar_root_q: Query<(Entity, &OverheadAncientBarRoot, &mut Node, &mut BorderColor)>,
    mut bar_fill_q: Query<
        (&OverheadAncientHpFill, &mut Node, &mut BackgroundColor),
        Without<OverheadAncientBarRoot>,
    >,
) {
    if !match_flow.is_in_game() {
        for (_, _, mut node, _) in &mut bar_root_q {
            node.display = Display::None;
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_query.single() else {
        return;
    };
    let my_team = hero_hud.0.team;

    for asnap in &latest_ancients.0 {
        let mut found_ent = None;
        for (ent, root, _, _) in &bar_root_q {
            if root.ancient_index == asnap.index {
                found_ent = Some(ent);
                break;
            }
        }
        if found_ent.is_none() && !asnap.is_dead {
            let aidx = asnap.index;
            commands
                .spawn((
                    OverheadAncientBarRoot { ancient_index: aidx },
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0.0),
                        top: px(0.0),
                        width: px(136.0),
                        height: px(12.0),
                        border: UiRect::all(px(2.0)),
                        border_radius: BorderRadius::all(px(4.0)),
                        overflow: Overflow::clip(),
                        display: Display::None,
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.10, 0.12, 0.16, 0.95)),
                    BackgroundColor(Color::srgba(0.06, 0.07, 0.10, 0.88)),
                ))
                .with_children(|bar| {
                    bar.spawn((
                        OverheadAncientHpFill { ancient_index: aidx },
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.16, 0.82, 0.36)),
                    ));
                });
        }
    }

    for (_, root, mut node, mut border) in &mut bar_root_q {
        let Some(asnap) = latest_ancients.0.get(root.ancient_index) else {
            node.display = Display::None;
            continue;
        };
        if asnap.is_dead {
            node.display = Display::None;
            continue;
        }
        let a_def = &config.map.ancients[asnap.index];
        let world_head = a_def.model_transform.location_vec() + Vec3::Y * a_def.hp_bar_height_offset;
        if let Ok(sp) = camera.world_to_viewport(cam_gtf, world_head) {
            node.display = Display::Flex;
            node.left = px(sp.x - 68.0);
            node.top = px(sp.y - 18.0);
            *border = if asnap.is_invulnerable {
                BorderColor::all(Color::srgb(0.45, 0.78, 1.0))
            } else {
                BorderColor::all(Color::srgba(0.95, 0.82, 0.30, 0.95))
            };
        } else {
            node.display = Display::None;
        }
    }

    for (fill, mut fnode, mut fbg) in &mut bar_fill_q {
        if let Some(asnap) = latest_ancients.0.get(fill.ancient_index) {
            let pct = ((asnap.hp / asnap.max_hp.max(1.0)) * 100.0).clamp(0.0, 100.0);
            fnode.width = percent(pct);
            *fbg = if asnap.team == my_team {
                Color::srgb(0.16, 0.82, 0.36).into()
            } else {
                Color::srgb(0.92, 0.22, 0.20).into()
            };
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn end_of_match_overlay_system(
    time: Res<Time>,
    match_flow: Res<ClientMatchFlow>,
    match_result: Res<LatestMatchResult>,
    spectator: Res<ClientSpectatorState>,
    hero_hud: Res<LatestHeroSnapshot>,
    top_bar: Res<LatestTopBarState>,
    mut post_match: ResMut<PostMatchFlowState>,
    mut next_screen: ResMut<NextState<AppScreenState>>,
    mut root_q: Query<(&mut Node, &mut BackgroundColor), With<EndOfMatchOverlayRoot>>,
    mut card_q: Query<(&mut BorderColor, &mut BackgroundColor), (With<EndOfMatchBannerCard>, Without<EndOfMatchOverlayRoot>)>,
    mut title_q: Query<(&mut Text, &mut TextColor), With<EndOfMatchTitleText>>,
    mut sub_q: Query<&mut Text, (With<EndOfMatchSubtitleText>, Without<EndOfMatchTitleText>)>,
    mut stats_q: Query<&mut Text, (With<EndOfMatchStatsText>, Without<EndOfMatchTitleText>, Without<EndOfMatchSubtitleText>)>,
) {
    let Ok((mut root_node, mut root_bg)) = root_q.single_mut() else {
        return;
    };
    let Some(winner) = match_result.0 else {
        root_node.display = Display::None;
        return;
    };
    if !match_flow.is_in_game() {
        root_node.display = Display::None;
        return;
    }

    if !post_match.started {
        post_match.started = true;
        post_match.countdown_secs = POST_MATCH_COUNTDOWN_SECS;
    } else {
        post_match.countdown_secs = (post_match.countdown_secs - time.delta_secs()).max(0.0);
        if post_match.countdown_secs <= 0.0 {
            next_screen.set(AppScreenState::PreGame);
        }
    }

    root_node.display = Display::Flex;
    let is_victory = winner == hero_hud.0.team;
    let pulse = (time.elapsed_secs() * 3.2).sin() * 0.5 + 0.5;
    *root_bg = BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.68 + pulse * 0.10));

    if let Ok((mut border, mut card_bg)) = card_q.single_mut() {
        if is_victory {
            *border = BorderColor::all(Color::srgb(0.25 + pulse * 0.45, 0.95, 0.55));
            *card_bg = BackgroundColor(Color::srgba(0.04, 0.14, 0.10, 0.95));
        } else {
            *border = BorderColor::all(Color::srgb(0.95, 0.20 + pulse * 0.25, 0.20));
            *card_bg = BackgroundColor(Color::srgba(0.16, 0.04, 0.05, 0.95));
        }
    }

    if let Ok((mut t, mut col)) = title_q.single_mut() {
        if spectator.is_spectator {
            match winner {
                TeamId::Dawn => {
                    **t = "DAWN VICTORY".to_string();
                    *col = TextColor(Color::srgb(0.30, 0.92, 0.98));
                }
                TeamId::Dusk => {
                    **t = "DUSK VICTORY".to_string();
                    *col = TextColor(Color::srgb(0.98, 0.72, 0.26));
                }
                TeamId::Neutral => {
                    **t = "MATCH ENDED".to_string();
                    *col = TextColor(Color::srgb(0.86, 0.90, 0.96));
                }
            }
        } else if is_victory {
            **t = "VICTORY".to_string();
            *col = TextColor(Color::srgb(0.30, 0.98, 0.65));
        } else {
            **t = "DEFEAT".to_string();
            *col = TextColor(Color::srgb(1.0, 0.30, 0.28));
        }
    }

    if let Ok(mut sub) = sub_q.single_mut() {
        let secs_left = post_match.countdown_secs.ceil() as u32;
        **sub = format!("{:?} TEAM WINS — RETURNING TO MENU IN {}s", winner, secs_left);
    }

    if let Ok(mut stats) = stats_q.single_mut() {
        let total_secs = top_bar.match_elapsed_secs.max(0.0) as u32;
        let h = &hero_hud.0;
        **stats = format!(
            "Time {:02}:{:02}  |  LVL {}  |  K {} / D {} / A {}  |  LH {}  DN {}  |  Gold {}",
            total_secs / 60,
            total_secs % 60,
            h.level,
            h.kills,
            h.deaths,
            h.assists,
            h.last_hits,
            h.denies,
            h.gold
        );
    }
}


// -----------------------------------------------------------------------------
// سیستم چت مینیمال درون بازی (مشابه Dota 2: Enter = چت تیمی، Shift+Enter = چت عمومی)
// -----------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ClientChatItem {
    entry: ChatMessageEntry,
    fade_remaining: f32,
}

#[derive(Resource, Default)]
struct ChatUiState {
    is_open: bool,
    just_opened: bool,
    all_chat: bool,
    draft_text: String,
    messages: Vec<ClientChatItem>,
    seen_ids: HashSet<u64>,
    dirty: bool,
}

#[derive(Component)]
struct ChatHudRoot;

#[derive(Component)]
struct ChatMessagesColumn;

#[derive(Component)]
struct ChatInputRow;

#[derive(Component)]
struct ChatModeBadgeText;

#[derive(Component)]
struct ChatDraftText;

fn spawn_chat_ui(commands: &mut Commands) {
    commands
        .spawn((
            ChatHudRoot,
            Pickable::IGNORE,
            GlobalZIndex(210),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                right: px(0.0),
                bottom: px(262.0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|outer| {
            outer
                .spawn((
                    Pickable::IGNORE,
                    Node {
                        width: px(500.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(6.0),
                        ..default()
                    },
                ))
                .with_children(|root| {
                    root.spawn((
                        ChatMessagesColumn,
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: px(4.0),
                            ..default()
                        },
                    ));

                    root.spawn((
                        ChatInputRow,
                        Pickable::IGNORE,
                        Node {
                            width: percent(100),
                            padding: UiRect::axes(px(10.0), px(7.0)),
                            column_gap: px(8.0),
                            align_items: AlignItems::Center,
                            border: UiRect::all(px(1.5)),
                            border_radius: BorderRadius::all(px(6.0)),
                            display: Display::None,
                            ..default()
                        },
                        BorderColor::all(Color::srgba(0.22, 0.78, 0.65, 0.90)),
                        BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.90)),
                    ))
                    .with_children(|row| {
                        row.spawn((
                            ChatModeBadgeText,
                            Text::new("[TEAM]"),
                            TextFont {
                                font_size: FontSize::Px(12.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.24, 0.92, 0.70)),
                        ));

                        row.spawn((
                            ChatDraftText,
                            Text::new("|"),
                            TextFont {
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.97, 1.0)),
                        ));
                    });
                });
        });
}

fn client_chat_input_system(
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    spectator: Res<ClientSpectatorState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut key_events: MessageReader<KeyboardInput>,
    mut net: ResMut<ClientNetwork>,
    mut chat_state: ResMut<ChatUiState>,
) {
    if !match_flow.is_in_game() || spectator.is_spectator {
        key_events.clear();
        if chat_state.is_open {
            chat_state.is_open = false;
            chat_state.draft_text.clear();
            chat_state.dirty = true;
        }
        return;
    }

    if !chat_state.is_open {
        key_events.clear();
        if keyboard.just_pressed(KeyCode::Enter) || keyboard.just_pressed(KeyCode::NumpadEnter) {
            chat_state.is_open = true;
            chat_state.just_opened = true;
            chat_state.all_chat =
                keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
            chat_state.draft_text.clear();
            chat_state.dirty = true;
        }
        return;
    }

    if chat_state.just_opened {
        chat_state.just_opened = false;
        key_events.clear();
        return;
    }

    for ev in key_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match ev.logical_key {
            Key::Escape => {
                chat_state.is_open = false;
                chat_state.draft_text.clear();
                chat_state.dirty = true;
                break;
            }
            Key::Enter => {
                let text = chat_state.draft_text.trim().to_string();
                if !text.is_empty() {
                    if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::SendChat {
                        all_chat: chat_state.all_chat,
                        text,
                    }) {
                        net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
                    }
                }
                chat_state.is_open = false;
                chat_state.draft_text.clear();
                chat_state.dirty = true;
                break;
            }
            Key::Backspace => {
                if chat_state.draft_text.pop().is_some() {
                    chat_state.dirty = true;
                }
            }
            Key::Space => {
                if chat_state.draft_text.chars().count() < config.chat.max_message_len {
                    chat_state.draft_text.push(' ');
                    chat_state.dirty = true;
                }
            }
            Key::Character(ref s) => {
                let mut added = false;
                for ch in s.chars() {
                    if ch.is_control() {
                        continue;
                    }
                    if chat_state.draft_text.chars().count() >= config.chat.max_message_len {
                        break;
                    }
                    chat_state.draft_text.push(ch);
                    added = true;
                }
                if added {
                    chat_state.dirty = true;
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_chat_ui_system(
    mut commands: Commands,
    time: Res<Time>,
    match_flow: Res<ClientMatchFlow>,
    mut chat_state: ResMut<ChatUiState>,
    mut root_q: Query<&mut Node, With<ChatHudRoot>>,
    mut input_row_q: Query<
        (&mut Node, &mut BorderColor),
        (With<ChatInputRow>, Without<ChatHudRoot>),
    >,
    mut badge_q: Query<(&mut Text, &mut TextColor), With<ChatModeBadgeText>>,
    mut draft_q: Query<
        (&mut Text, &mut TextColor),
        (With<ChatDraftText>, Without<ChatModeBadgeText>),
    >,
    msg_col_q: Query<(Entity, Option<&Children>), With<ChatMessagesColumn>>,
) {
    let Ok(mut root_node) = root_q.single_mut() else {
        return;
    };
    if !match_flow.is_in_game() {
        root_node.display = Display::None;
        return;
    }
    root_node.display = Display::Flex;

    let dt = time.delta_secs();
    if !chat_state.is_open {
        let mut faded_any = false;
        for item in &mut chat_state.messages {
            if item.fade_remaining > 0.0 {
                item.fade_remaining = (item.fade_remaining - dt).max(0.0);
                if item.fade_remaining <= 0.0 {
                    faded_any = true;
                }
            }
        }
        if faded_any {
            chat_state.dirty = true;
        }
    }

    if let Ok((mut row_node, mut row_border)) = input_row_q.single_mut() {
        row_node.display = if chat_state.is_open {
            Display::Flex
        } else {
            Display::None
        };
        *row_border = if chat_state.all_chat {
            BorderColor::all(Color::srgba(0.96, 0.72, 0.20, 0.92))
        } else {
            BorderColor::all(Color::srgba(0.22, 0.84, 0.65, 0.92))
        };
    }

    if chat_state.is_open {
        if let Ok((mut badge_txt, mut badge_col)) = badge_q.single_mut() {
            if chat_state.all_chat {
                **badge_txt = "[ALL]".to_string();
                *badge_col = TextColor(Color::srgb(0.98, 0.76, 0.24));
            } else {
                **badge_txt = "[TEAM]".to_string();
                *badge_col = TextColor(Color::srgb(0.26, 0.92, 0.70));
            }
        }
        if let Ok((mut draft_txt, mut draft_col)) = draft_q.single_mut() {
            let cursor = if (time.elapsed_secs() * 2.4).sin() >= 0.0 {
                "|"
            } else {
                ""
            };
            if chat_state.draft_text.is_empty() {
                **draft_txt = format!("{} Type message... (Enter: Send, Esc: Cancel)", cursor);
                *draft_col = TextColor(Color::srgba(0.68, 0.74, 0.82, 0.75));
            } else {
                **draft_txt = format!("{}{}", chat_state.draft_text, cursor);
                *draft_col = TextColor(Color::srgb(0.96, 0.98, 1.0));
            }
        }
    }

    if !chat_state.dirty {
        return;
    }
    chat_state.dirty = false;

    if let Ok((col_ent, children_opt)) = msg_col_q.single() {
        if let Some(children) = children_opt {
            for child in children.iter() {
                safe_despawn(&mut commands, child);
            }
        }
        commands.entity(col_ent).with_children(|col| {
            for item in &chat_state.messages {
                if !chat_state.is_open && item.fade_remaining <= 0.0 {
                    continue;
                }
                let e = &item.entry;
                match e.kind {
                    ChatMessageKind::SystemDisconnect => {
                        col.spawn((
                            Pickable::IGNORE,
                            Node {
                                padding: UiRect::axes(px(9.0), px(4.0)),
                                column_gap: px(6.0),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.24, 0.04, 0.05, 0.82)),
                        ))
                        .with_children(|line| {
                            line.spawn((
                                Text::new(&e.text),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.32, 0.32)),
                            ));
                        });
                    }
                    ChatMessageKind::SystemReconnect => {
                        col.spawn((
                            Pickable::IGNORE,
                            Node {
                                padding: UiRect::axes(px(9.0), px(4.0)),
                                column_gap: px(6.0),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.04, 0.22, 0.09, 0.82)),
                        ))
                        .with_children(|line| {
                            line.spawn((
                                Text::new(&e.text),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.28, 0.98, 0.50)),
                            ));
                        });
                    }
                    ChatMessageKind::PlayerTeam | ChatMessageKind::PlayerAll => {
                        let scope_tag = if e.all_chat { "[ALL]" } else { "[TEAM]" };
                        let scope_col = if e.all_chat {
                            Color::srgb(0.98, 0.76, 0.24)
                        } else {
                            Color::srgb(0.26, 0.92, 0.70)
                        };
                        let name_col = if e.sender_team == TeamId::Dawn {
                            Color::srgb(0.32, 0.95, 0.65)
                        } else {
                            Color::srgb(0.96, 0.36, 0.32)
                        };

                        col.spawn((
                            Pickable::IGNORE,
                            Node {
                                padding: UiRect::axes(px(9.0), px(4.0)),
                                column_gap: px(5.0),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.68)),
                        ))
                        .with_children(|line| {
                            line.spawn((
                                Text::new(scope_tag),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(scope_col),
                            ));
                            line.spawn((
                                Text::new(format!("{}:", e.sender_name)),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(name_col),
                            ));
                            line.spawn((
                                Text::new(&e.text),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.94, 0.96, 0.99)),
                            ));
                        });
                    }
                }
            }
        });
    }
}


// -----------------------------------------------------------------------------
// سیستم پینگ تیمی (Alt + Left Click روی دنیای ۳بعدی یا مینی‌مپ)
// -----------------------------------------------------------------------------

#[derive(Resource, Default)]
struct ClientPingState {
    seen_ids: HashSet<u64>,
}

#[derive(Component)]
struct WorldPingRing {
    timer: Timer,
    base_radius: f32,
}

#[derive(Component)]
struct WorldPingBeam {
    timer: Timer,
    base_pos: Vec3,
    beam_height: f32,
}

#[derive(Component)]
struct WorldPingBadge {
    world_pos: Vec3,
    timer: Timer,
}

#[derive(Component)]
struct MinimapPingDot {
    uv: Vec2,
    timer: Timer,
}

fn spawn_team_ping_visuals(
    commands: &mut Commands,
    config: &GameConfig,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    minimap_ent_opt: Option<Entity>,
    world_pos: Vec3,
    sender_name: &str,
) {
    let dur = config.ping.duration_secs;
    let ring_r = config.ping.world_ring_radius;
    let beam_h = config.ping.beam_height;

    let ping_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.20, 0.96, 0.86, 0.92),
        emissive: LinearRgba::new(1.5, 9.0, 8.0, 0.92),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    commands.spawn((
        WorldPingRing {
            timer: Timer::from_seconds(dur, TimerMode::Once),
            base_radius: ring_r,
        },
        Mesh3d(meshes.add(Torus::new(0.78, 1.0))),
        MeshMaterial3d(ping_mat.clone()),
        Transform::from_translation(world_pos + Vec3::Y * 0.14)
            .with_scale(Vec3::splat(ring_r * 0.2)),
        NotShadowCaster,
    ));

    commands.spawn((
        WorldPingBeam {
            timer: Timer::from_seconds(dur, TimerMode::Once),
            base_pos: world_pos,
            beam_height: beam_h,
        },
        Mesh3d(meshes.add(Cylinder::new(0.16, beam_h))),
        MeshMaterial3d(ping_mat),
        Transform::from_translation(world_pos + Vec3::Y * (beam_h * 0.5)),
        PointLight {
            color: Color::srgb(0.22, 0.96, 0.88),
            intensity: 260_000.0,
            range: 12.0,
            shadow_maps_enabled: false,
            ..default()
        },
        NotShadowCaster,
    ));

    commands
        .spawn((
            WorldPingBadge {
                world_pos: world_pos + Vec3::Y * 2.6,
                timer: Timer::from_seconds(dur, TimerMode::Once),
            },
            Pickable::IGNORE,
            GlobalZIndex(205),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                padding: UiRect::axes(px(9.0), px(4.0)),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(6.0)),
                ..default()
            },
            BorderColor::all(Color::srgb(0.22, 0.96, 0.88)),
            BackgroundColor(Color::srgba(0.03, 0.12, 0.14, 0.88)),
        ))
        .with_children(|b| {
            b.spawn((
                Text::new(format!("! {}", sender_name)),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.45, 1.0, 0.92)),
            ));
        });

    if let Some(minimap_ent) = minimap_ent_opt {
        let uv = world_to_minimap_uv(config, world_pos.x, world_pos.z);
        commands.entity(minimap_ent).with_children(|parent| {
            parent.spawn((
                MinimapPingDot {
                    uv,
                    timer: Timer::from_seconds(dur, TimerMode::Once),
                },
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(uv.x * MINIMAP_WIDTH_PX - 10.0),
                    top: px(uv.y * MINIMAP_HEIGHT_PX - 10.0),
                    width: px(20.0),
                    height: px(20.0),
                    border: UiRect::all(px(2.5)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(Color::srgb(0.22, 0.98, 0.88)),
                BackgroundColor(Color::srgba(0.22, 0.98, 0.88, 0.35)),
            ));
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn client_ping_input_system(
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    match_result: Res<LatestMatchResult>,
    spectator: Res<ClientSpectatorState>,
    chat_state: Res<ChatUiState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    physics_world: Res<CustomPhysicsWorld>,
    render_state: Res<ClientRenderState>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut net: ResMut<ClientNetwork>,
) {
    if !match_flow.is_in_game() || match_result.0.is_some() || chat_state.is_open || spectator.is_spectator {
        return;
    }

    let alt_held = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);
    if !alt_held || !mouse_button.just_pressed(MouseButton::Left) {
        return;
    }

    let Ok(window) = window_query.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };

    let min_x = window.width() - MINIMAP_MARGIN_PX - MINIMAP_WIDTH_PX;
    let max_x = window.width() - MINIMAP_MARGIN_PX;
    let min_y = window.height() - MINIMAP_MARGIN_PX - MINIMAP_HEIGHT_PX;
    let max_y = window.height() - MINIMAP_MARGIN_PX;

    let mut ping_world_pos: Option<Vec3> = None;

    if cursor.x >= min_x && cursor.x <= max_x && cursor.y >= min_y && cursor.y <= max_y {
        let u = ((cursor.x - min_x) / MINIMAP_WIDTH_PX).clamp(0.0, 1.0);
        let v = ((cursor.y - min_y) / MINIMAP_HEIGHT_PX).clamp(0.0, 1.0);
        let wx = (u - 0.5) * config.map.map_dimensions.0;
        let wz = (v - 0.5) * config.map.map_dimensions.1;
        let ground_y = physics_world
            .cast_ray(
                Vec3::new(wx, 25.0, wz),
                Vec3::NEG_Y,
                50.0,
                soldier_collision_groups(),
                |_| true,
            )
            .map(|(_, hit)| hit.point.y)
            .unwrap_or(0.0);
        ping_world_pos = Some(Vec3::new(wx, ground_y, wz));
    } else if let Ok((camera, cam_gtf)) = camera_query.single() {
        if let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor) {
            if let Some((_, hit)) = physics_world.cast_ray(
                ray.origin,
                *ray.direction,
                350.0,
                soldier_collision_groups(),
                |_| true,
            ) {
                ping_world_pos = Some(hit.point);
            } else if ray.direction.y.abs() > 1e-4 {
                let t = (render_state.soldier_pos.y - ray.origin.y) / ray.direction.y;
                if t > 0.0 {
                    ping_world_pos = Some(ray.origin + *ray.direction * t);
                }
            }
        }
    }

    if let Some(world_pos) = ping_world_pos {
        if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::SendPing { world_pos }) {
            net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_ping_visuals_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    camera_query: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut ring_q: Query<(Entity, &mut Transform, &mut WorldPingRing)>,
    mut beam_q: Query<
        (Entity, &mut Transform, &mut WorldPingBeam),
        Without<WorldPingRing>,
    >,
    mut badge_q: Query<(Entity, &mut WorldPingBadge, &mut Node, &mut Visibility)>,
    mut mini_q: Query<
        (Entity, &mut MinimapPingDot, &mut Node),
        Without<WorldPingBadge>,
    >,
) {
    let dt = time.delta();
    let t = time.elapsed_secs();
    let pulse_spd = config.ping.minimap_pulse_speed;

    for (ent, mut tf, mut ring) in &mut ring_q {
        ring.timer.tick(dt);
        let frac = ring.timer.fraction();
        let pulse = ((frac * 3.0).fract()).powf(0.65);
        let s = ring.base_radius * (0.25 + pulse * 0.95);
        tf.scale = Vec3::new(s, (1.0 - frac).max(0.15), s);
        if ring.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut tf, mut beam) in &mut beam_q {
        beam.timer.tick(dt);
        let rem = (1.0 - beam.timer.fraction()).max(0.05);
        tf.translation = beam.base_pos + Vec3::Y * (beam.beam_height * 0.5);
        tf.scale = Vec3::new(rem, 1.0, rem);
        if beam.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }

    let cam_opt = camera_query.single().ok();
    for (ent, mut badge, mut node, mut vis) in &mut badge_q {
        badge.timer.tick(dt);
        if badge.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        if let Some((camera, cam_gtf)) = cam_opt {
            let bob = (t * 4.5).sin() * 0.25;
            if let Ok(sp) = camera.world_to_viewport(cam_gtf, badge.world_pos + Vec3::Y * bob) {
                *vis = Visibility::Visible;
                node.left = px(sp.x - 28.0);
                node.top = px(sp.y - 14.0);
            } else {
                *vis = Visibility::Hidden;
            }
        }
    }

    for (ent, mut dot, mut node) in &mut mini_q {
        dot.timer.tick(dt);
        if dot.timer.is_finished() {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let pulse = (t * pulse_spd).sin() * 0.5 + 0.5;
        let size = 10.0 + pulse * 14.0;
        node.width = px(size);
        node.height = px(size);
        node.left = px(dot.uv.x * MINIMAP_WIDTH_PX - size * 0.5);
        node.top = px(dot.uv.y * MINIMAP_HEIGHT_PX - size * 0.5);
    }
}


// -----------------------------------------------------------------------------
// سیستم توقف بازی (Pause / Unpause با F9 — طراحی مینیمال)
// -----------------------------------------------------------------------------

#[derive(Resource)]
struct LatestPauseState(PauseSnapshot);

impl Default for LatestPauseState {
    fn default() -> Self {
        Self(PauseSnapshot {
            phase: PausePhase::Running,
            paused_by_team: None,
            paused_by_name: String::new(),
            is_disconnect_pause: false,
            lock_remaining_secs: 0.0,
            countdown_remaining_secs: 0.0,
            your_team_pauses_left: 0,
            your_team_time_left_secs: 0.0,
            your_player_cooldown_secs: 0.0,
            can_you_unpause: false,
        })
    }
}

#[derive(Component)]
struct PauseOverlayRoot;

#[derive(Component)]
struct PauseBannerBox;

#[derive(Component)]
struct PauseTitleText;

#[derive(Component)]
struct PauseMetaText;

#[derive(Component)]
struct PauseCountdownText;

fn spawn_pause_overlay_ui(commands: &mut Commands) {
    commands
        .spawn((
            PauseOverlayRoot,
            Pickable::IGNORE,
            GlobalZIndex(235),
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                padding: UiRect::top(px(74.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.38)),
        ))
        .with_children(|root| {
            root.spawn((
                PauseBannerBox,
                Pickable::IGNORE,
                Node {
                    padding: UiRect::axes(px(22.0), px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4.0),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(10.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.95, 0.78, 0.24, 0.90)),
                BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.92)),
            ))
            .with_children(|card| {
                card.spawn((
                    PauseTitleText,
                    Text::new("PAUSED"),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.98, 0.84, 0.30)),
                ));
                card.spawn((
                    PauseMetaText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.86, 0.90, 0.96)),
                ));
            });

            root.spawn((
                PauseCountdownText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(68.0),
                    ..default()
                },
                TextColor(Color::srgb(0.98, 0.88, 0.32)),
                Node {
                    position_type: PositionType::Absolute,
                    top: px(170.0),
                    display: Display::None,
                    ..default()
                },
            ));
        });
}

fn client_pause_input_system(
    match_flow: Res<ClientMatchFlow>,
    match_result: Res<LatestMatchResult>,
    spectator: Res<ClientSpectatorState>,
    chat_state: Res<ChatUiState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut net: ResMut<ClientNetwork>,
) {
    if !match_flow.is_in_game() || match_result.0.is_some() || chat_state.is_open || spectator.is_spectator {
        return;
    }
    if keyboard.just_pressed(KeyCode::F9) {
        if let Ok(bytes) = bincode::serialize(&ClientLobbyMessage::TogglePause) {
            net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_pause_overlay_ui_system(
    match_flow: Res<ClientMatchFlow>,
    match_result: Res<LatestMatchResult>,
    pause_state: Res<LatestPauseState>,
    mut root_q: Query<(&mut Node, &mut BackgroundColor), With<PauseOverlayRoot>>,
    mut banner_q: Query<
        &mut Node,
        (With<PauseBannerBox>, Without<PauseOverlayRoot>, Without<PauseCountdownText>),
    >,
    mut title_q: Query<&mut Text, With<PauseTitleText>>,
    mut meta_q: Query<&mut Text, (With<PauseMetaText>, Without<PauseTitleText>)>,
    mut cd_q: Query<
        (&mut Node, &mut Text),
        (
            With<PauseCountdownText>,
            Without<PauseOverlayRoot>,
            Without<PauseBannerBox>,
            Without<PauseTitleText>,
            Without<PauseMetaText>,
        ),
    >,
) {
    if !pause_state.is_changed() && !match_flow.is_changed() && !match_result.is_changed() {
        return;
    }
    let Ok((mut root_node, mut root_bg)) = root_q.single_mut() else {
        return;
    };
    let ps = &pause_state.0;
    if !match_flow.is_in_game() || match_result.0.is_some() || ps.phase == PausePhase::Running {
        root_node.display = Display::None;
        return;
    }

    root_node.display = Display::Flex;
    match ps.phase {
        PausePhase::Running => {}
        PausePhase::Paused => {
            *root_bg = BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.42));
            if let Ok(mut bn) = banner_q.single_mut() {
                bn.display = Display::Flex;
            }
            if let Ok((mut cdn, _)) = cd_q.single_mut() {
                cdn.display = Display::None;
            }
            if let Ok(mut t) = title_q.single_mut() {
                **t = if ps.is_disconnect_pause {
                    "PAUSED (DISCONNECT)".to_string()
                } else {
                    "PAUSED".to_string()
                };
            }
            if let Ok(mut m) = meta_q.single_mut() {
                let bank_s = ps.your_team_time_left_secs.ceil() as u32;
                let action_hint = if ps.can_you_unpause {
                    "[F9] Unpause".to_string()
                } else {
                    format!("Locked {}s", ps.lock_remaining_secs.ceil() as u32)
                };
                **m = format!(
                    "{}  •  Pauses: {}  •  Bank: {:02}:{:02}  •  {}",
                    ps.paused_by_name,
                    ps.your_team_pauses_left,
                    bank_s / 60,
                    bank_s % 60,
                    action_hint
                );
            }
        }
        PausePhase::UnpauseCountdown => {
            *root_bg = BackgroundColor(Color::srgba(0.02, 0.03, 0.05, 0.22));
            if let Ok(mut bn) = banner_q.single_mut() {
                bn.display = Display::None;
            }
            if let Ok((mut cdn, mut cdt)) = cd_q.single_mut() {
                cdn.display = Display::Flex;
                let sec = ps.countdown_remaining_secs.ceil().max(1.0) as u32;
                **cdt = format!("{}", sec);
            }
        }
    }
}


fn update_hero_stamina_hud_system(
    hero_state: Res<LatestHeroSnapshot>,
    mut fill_q: Query<(&mut Node, &mut BackgroundColor), With<HeroStaminaBarFill>>,
    mut txt_q: Query<&mut Text, With<HeroStaminaBarText>>,
    mut last_stamina_sig: Local<Option<(i32, i32, i32)>>,
) {
    if !hero_state.is_changed() {
        return;
    }
    let h = &hero_state.0;
    let sig = (
        h.stamina.round() as i32,
        h.max_stamina.round() as i32,
        (h.stamina_regen_per_sec * 10.0).round() as i32,
    );
    if *last_stamina_sig == Some(sig) {
        return;
    }
    *last_stamina_sig = Some(sig);
    let pct = ((h.stamina / h.max_stamina.max(1.0)) * 100.0).clamp(0.0, 100.0);
    if let Ok((mut node, mut bg)) = fill_q.single_mut() {
        let next_w = percent(pct);
        if node.width != next_w {
            node.width = next_w;
        }
        let next_col = if pct >= 30.0 {
            Color::srgb(0.14, 0.58, 0.96)
        } else {
            Color::srgb(0.10, 0.36, 0.72)
        };
        if bg.0 != next_col {
            bg.0 = next_col;
        }
    }
    if let Ok(mut t) = txt_q.single_mut() {
        let next = format!(
            "STAMINA  {:.0} / {:.0} (+{:.1}/s)",
            h.stamina, h.max_stamina, h.stamina_regen_per_sec
        );
        set_text_if_changed(&mut t, &next);
    }
}


fn twist_around_y(q: Quat) -> Quat {
    let t = Quat::from_xyzw(0.0, q.y, 0.0, q.w);
    if t.length_squared() > 1e-8 {
        t.normalize()
    } else {
        Quat::IDENTITY
    }
}

fn model_space_rot_to_soldier_root(
    start_entity: Entity,
    soldier_marker_q: &Query<(), With<SoldierMarker>>,
    parents_q: &Query<&ChildOf>,
    tf_q: &Query<&Transform, Without<SoldierSpineRootBone>>,
) -> Quat {
    let mut acc = Quat::IDENTITY;
    let mut cur = start_entity;
    for _ in 0..32 {
        if soldier_marker_q.contains(cur) {
            break;
        }
        if let Ok(tf) = tf_q.get(cur) {
            acc = tf.rotation * acc;
        }
        if let Ok(parent) = parents_q.get(cur) {
            cur = parent.parent();
        } else {
            break;
        }
    }
    acc
}

fn compensate_upper_body_hips_twist_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    mut render_state: ResMut<ClientRenderState>,
    soldier_marker_q: Query<(), With<SoldierMarker>>,
    parents_q: Query<&ChildOf>,
    hips_q: Query<Entity, (With<SoldierHipsBone>, Without<SoldierSpineRootBone>)>,
    tf_q: Query<&Transform, Without<SoldierSpineRootBone>>,
    mut spine_q: Query<(Entity, &mut Transform), (With<SoldierSpineRootBone>, Without<SoldierHipsBone>)>,
) {
    if !match_flow.is_in_game() {
        return;
    }
    let Ok(hips_ent) = hips_q.single() else {
        return;
    };
    let Ok((spine_ent, mut spine_tf)) = spine_q.single_mut() else {
        return;
    };

    let q_hips_model = model_space_rot_to_soldier_root(hips_ent, &soldier_marker_q, &parents_q, &tf_q);
    let q_spine_parent_model = if let Ok(parent) = parents_q.get(spine_ent) {
        model_space_rot_to_soldier_root(parent.parent(), &soldier_marker_q, &parents_q, &tf_q)
    } else {
        q_hips_model
    };

    let cur_twist = twist_around_y(q_hips_model);
    if !render_state.traversal_active
        && (render_state.current_locomotion == "idle"
            || (render_state.neutral_hips_twist.is_none()
                && render_state.current_locomotion.ends_with("_forward")))
    {
        render_state.neutral_hips_twist = Some(cur_twist);
    }

    if !render_state.traversal_active
        && render_state.previous_upper_anim != render_state.current_locomotion
    {
        if let Some(neutral_twist) = render_state.neutral_hips_twist {
            let mut delta_twist = neutral_twist * cur_twist.inverse();
            if delta_twist.w < 0.0 {
                delta_twist = -delta_twist;
            }
            let local_yaw_comp =
                q_spine_parent_model.inverse() * delta_twist * q_spine_parent_model;
            spine_tf.rotation = local_yaw_comp * spine_tf.rotation;
        }
    }

    // چرخش نرم بالاتنه در محور عمودی (Pitch) به سمت هدف سه‌بعدی (aim_hit_pos) در فضای ریشه هیرو
    let can_pitch = !render_state.is_dead
        && !render_state.traversal_active
        && !render_state.current_locomotion.starts_with("climbing_");
    let target_pitch = if can_pitch {
        let chest_pos = render_state.soldier_pos
            + Vec3::new(0.0, config.soldier.aim_plane_height_offset, 0.0);
        let dir = (render_state.aim_hit_pos - chest_pos).normalize_or_zero();
        let horiz = (dir.x * dir.x + dir.z * dir.z).sqrt().max(0.001);
        dir.y.atan2(horiz).clamp(-1.25, 1.25)
    } else {
        0.0
    };
    let alpha = (1.0 - (-16.0 * time.delta_secs()).exp()).clamp(0.0, 1.0);
    render_state.smoothed_aim_pitch += (target_pitch - render_state.smoothed_aim_pitch) * alpha;
    if render_state.smoothed_aim_pitch.abs() > 0.001 {
        let model_pitch = Quat::from_rotation_x(-render_state.smoothed_aim_pitch);
        let local_pitch = q_spine_parent_model.inverse() * model_pitch * q_spine_parent_model;
        spine_tf.rotation = local_pitch * spine_tf.rotation;
    }
}


// -----------------------------------------------------------------------------
// نمایشگر مینیمال آمار شبکه و فریم‌ریت در بالا سمت راست (FPS / Ping / Packet Loss)
// -----------------------------------------------------------------------------

#[derive(Resource)]
struct ClientTelemetryState {
    fps_smoothed: f32,
    last_server_tick: Option<u64>,
    tick_gaps_window: Vec<u64>,
    loss_sample_timer: f32,
    packet_loss_in_pct: f32,
    refresh_timer: f32,
}

impl Default for ClientTelemetryState {
    fn default() -> Self {
        Self {
            fps_smoothed: 60.0,
            last_server_tick: None,
            tick_gaps_window: Vec::with_capacity(128),
            loss_sample_timer: 0.0,
            packet_loss_in_pct: 0.0,
            refresh_timer: 0.0,
        }
    }
}

#[derive(Component)]
struct TelemetryTopRowText;

#[derive(Component)]
struct TelemetryLossRowText;

#[derive(Component)]
struct TelemetryDrawRowText;

#[derive(Component)]
struct TelemetryGpuRowText;

#[derive(Default)]
struct TelemetryFrameStats {
    window_max_ms: f32,
    samples_ms: Vec<f32>,
}

#[derive(SystemParam)]
struct TelemetryRenderQueries<'w, 's> {
    diagnostics: Res<'w, DiagnosticsStore>,
    mesh_q: Query<
        'w,
        's,
        (
            &'static ViewVisibility,
            Has<NotShadowCaster>,
            Option<&'static MeshMaterial3d<StandardMaterial>>,
        ),
        With<Mesh3d>,
    >,
    lights_q: Query<'w, 's, &'static ViewVisibility, With<PointLight>>,
    std_mats: Res<'w, Assets<StandardMaterial>>,
    text_q: ParamSet<
        'w,
        's,
        (
            Query<'w, 's, (&'static mut Text, &'static mut TextColor), With<TelemetryTopRowText>>,
            Query<'w, 's, (&'static mut Text, &'static mut TextColor), With<TelemetryLossRowText>>,
            Query<'w, 's, (&'static mut Text, &'static mut Node), With<TelemetryDrawRowText>>,
            Query<'w, 's, (&'static mut Text, &'static mut Node), With<TelemetryGpuRowText>>,
        ),
    >,
}

fn spawn_telemetry_hud_ui(commands: &mut Commands) {
    commands
        .spawn((
            Pickable::IGNORE,
            GlobalZIndex(210),
            Node {
                position_type: PositionType::Absolute,
                top: px(10.0),
                right: px(14.0),
                padding: UiRect::axes(px(10.0), px(5.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(2.0),
                border: UiRect::all(px(1.0)),
                border_radius: BorderRadius::all(px(6.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.28, 0.36, 0.48, 0.50)),
            BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.78)),
        ))
        .with_children(|box_node| {
            box_node.spawn((
                TelemetryTopRowText,
                Text::new("FPS 60  |  PING 0ms"),
                TextFont {
                    font_size: FontSize::Px(11.5),
                    ..default()
                },
                TextColor(Color::srgb(0.86, 0.92, 0.98)),
            ));
            box_node.spawn((
                TelemetryLossRowText,
                Text::new("IN 0.0%  |  OUT 0.0%"),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.74, 0.84, 0.94)),
            ));
            box_node.spawn((
                TelemetryDrawRowText,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new("DC ~0  |  MESH 0"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.68, 0.88, 0.82)),
            ));
            box_node.spawn((
                TelemetryGpuRowText,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new("RND CPU 0.0ms  |  GPU N/A"),
                TextFont {
                    font_size: FontSize::Px(10.5),
                    ..default()
                },
                TextColor(Color::srgb(0.82, 0.78, 0.96)),
            ));
        });
}

fn update_telemetry_hud_system(
    time: Res<Time>,
    config: Res<GameConfig>,
    net: Res<ClientNetwork>,
    mut telemetry: ResMut<ClientTelemetryState>,
    mut frame_stats: Local<TelemetryFrameStats>,
    mut rq: TelemetryRenderQueries,
) {
    let dt = time.delta_secs();
    if dt > 1e-4 {
        let inst_fps = (1.0 / dt).clamp(1.0, 999.0);
        telemetry.fps_smoothed = telemetry.fps_smoothed * 0.92 + inst_fps * 0.08;
        let frame_ms = dt * 1000.0;
        if frame_ms > frame_stats.window_max_ms {
            frame_stats.window_max_ms = frame_ms;
        }
        if frame_stats.samples_ms.len() < 240 {
            frame_stats.samples_ms.push(frame_ms);
        }
    }

    telemetry.loss_sample_timer += dt;
    if telemetry.loss_sample_timer >= 2.0 {
        telemetry.loss_sample_timer = 0.0;
        if !telemetry.tick_gaps_window.is_empty() {
            telemetry.tick_gaps_window.sort_unstable();
            let base_step = telemetry.tick_gaps_window[telemetry.tick_gaps_window.len() / 2].max(1);
            let mut expected: u64 = 0;
            let mut lost: u64 = 0;
            for &gap in &telemetry.tick_gaps_window {
                if gap <= base_step {
                    expected += 1;
                } else {
                    let exp = ((gap + base_step / 2) / base_step).max(1);
                    expected += exp;
                    lost += exp.saturating_sub(1);
                }
            }
            let raw = (lost as f32 / expected.max(1) as f32) * 100.0;
            telemetry.packet_loss_in_pct = (telemetry.packet_loss_in_pct * 0.4 + raw * 0.6).clamp(0.0, 100.0);
            if telemetry.packet_loss_in_pct < 0.05 {
                telemetry.packet_loss_in_pct = 0.0;
            }
            telemetry.tick_gaps_window.clear();
        } else {
            telemetry.packet_loss_in_pct = 0.0;
        }
    }

    telemetry.refresh_timer += dt;
    if telemetry.refresh_timer < config.telemetry.refresh_interval_secs {
        return;
    }
    telemetry.refresh_timer = 0.0;

    let ping_ms = (net.client.rtt() * 1000.0).max(0.0) as u32;
    let loss_out_pct = (net.client.packet_loss() * 100.0).clamp(0.0, 100.0) as f32;
    let diag_fps = rq
        .diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .map(|v| v.round() as u32)
        .unwrap_or_else(|| telemetry.fps_smoothed.round() as u32);
    let avg_ms = rq
        .diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FRAME_TIME)
        .and_then(|d| d.smoothed())
        .unwrap_or_else(|| (1000.0 / telemetry.fps_smoothed.max(1.0)) as f64);

    let one_pct_low_fps = if !frame_stats.samples_ms.is_empty() {
        frame_stats.samples_ms.sort_by(|a, b| b.total_cmp(a));
        let top_idx = (frame_stats.samples_ms.len() / 100).max(0);
        let p99_ms = frame_stats.samples_ms[top_idx].max(0.5);
        (1000.0 / p99_ms).round() as u32
    } else {
        diag_fps
    };
    let max_ms = frame_stats.window_max_ms;
    frame_stats.window_max_ms = 0.0;
    frame_stats.samples_ms.clear();

    let loss_in = telemetry.packet_loss_in_pct;
    let show_render = config.telemetry.show_detailed_render_stats;

    if let Ok((mut text, mut color)) = rq.text_q.p0().single_mut() {
        **text = if show_render {
            format!(
                "FPS {} (1%L {}) | {:.1}ms (MAX {:.1}ms) | PING {}ms",
                diag_fps, one_pct_low_fps, avg_ms, max_ms, ping_ms
            )
        } else {
            format!("FPS {}  |  PING {}ms", diag_fps, ping_ms)
        };
        *color = if ping_ms >= config.telemetry.high_ping_critical_ms
            || diag_fps < config.telemetry.low_fps_critical_threshold
        {
            TextColor(Color::srgb(0.98, 0.40, 0.36))
        } else if ping_ms >= config.telemetry.high_ping_warning_ms
            || diag_fps < config.telemetry.low_fps_warning_threshold
        {
            TextColor(Color::srgb(0.96, 0.82, 0.34))
        } else {
            TextColor(Color::srgb(0.86, 0.92, 0.98))
        };
    }

    let entity_count = rq
        .diagnostics
        .get(&EntityCountDiagnosticsPlugin::ENTITY_COUNT)
        .and_then(|d| d.value())
        .map(|v| v as u32)
        .unwrap_or(0);

    if let Ok((mut text, mut color)) = rq.text_q.p1().single_mut() {
        **text = if show_render {
            let active_lights = rq.lights_q.iter().filter(|v| v.get()).count();
            format!(
                "IN {:.1}%  |  OUT {:.1}%  |  ENT {}  |  LIGHTS {}",
                loss_in, loss_out_pct, entity_count, active_lights
            )
        } else {
            format!("IN {:.1}%  |  OUT {:.1}%", loss_in, loss_out_pct)
        };
        *color = if loss_in >= 5.0 || loss_out_pct >= 5.0 {
            TextColor(Color::srgb(0.98, 0.40, 0.36))
        } else if loss_in >= 2.0 || loss_out_pct >= 2.0 {
            TextColor(Color::srgb(0.96, 0.82, 0.34))
        } else {
            TextColor(Color::srgb(0.74, 0.84, 0.94))
        };
    }

    if let Ok((mut text, mut node)) = rq.text_q.p2().single_mut() {
        if show_render {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            let mut vis_total = 0u32;
            let mut vis_opaque = 0u32;
            let mut vis_transparent = 0u32;
            let mut shadow_casters = 0u32;
            for (vis, no_shadow, std_mat_opt) in &rq.mesh_q {
                if !vis.get() {
                    continue;
                }
                vis_total += 1;
                if !no_shadow {
                    shadow_casters += 1;
                }
                let is_trans = match std_mat_opt {
                    Some(h) => rq
                        .std_mats
                        .get(&h.0)
                        .map(|m| !matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)))
                        .unwrap_or(false),
                    None => true,
                };
                if is_trans {
                    vis_transparent += 1;
                } else {
                    vis_opaque += 1;
                }
            }
            // تخمین تعداد Draw Callها: هر مش شفاف/شیدر اختصاصی ۱ draw call + هر سایه‌گیر در ۲ کسکید + دسته‌های ماتریال مات
            let est_dc = vis_transparent + (shadow_casters * 2) + (vis_opaque / 4).max(1);
            **text = format!(
                "EST_DC ~{}  |  MESH {} (OPQ {} / TRN {})  |  SHD {}",
                est_dc, vis_total, vis_opaque, vis_transparent, shadow_casters
            );
        } else if node.display != Display::None {
            node.display = Display::None;
        }
    }

    if let Ok((mut text, mut node)) = rq.text_q.p3().single_mut() {
        if show_render {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            let mut cpu_ms = 0.0_f64;
            let mut gpu_ms = 0.0_f64;
            let mut has_gpu = false;
            let mut vtx_invoc = 0.0_f64;
            let mut frag_invoc = 0.0_f64;
            let mut has_pipe = false;

            for diag in rq.diagnostics.iter() {
                let p = diag.path().as_str();
                if !p.starts_with("render/") {
                    continue;
                }
                if p.ends_with("/elapsed_cpu") {
                    if let Some(v) = diag.smoothed() {
                        cpu_ms += v;
                    }
                } else if p.ends_with("/elapsed_gpu") {
                    if let Some(v) = diag.smoothed() {
                        gpu_ms += v;
                        has_gpu = true;
                    }
                } else if p.ends_with("/vertex_shader_invocations") {
                    if let Some(v) = diag.value() {
                        vtx_invoc += v;
                        has_pipe = true;
                    }
                } else if p.ends_with("/fragment_shader_invocations") {
                    if let Some(v) = diag.value() {
                        frag_invoc += v;
                        has_pipe = true;
                    }
                }
            }

            let gpu_str = if has_gpu {
                format!("{:.2}ms", gpu_ms)
            } else {
                "N/A".to_string()
            };
            let pipe_str = if has_pipe {
                format!("VTX {:.0}K  |  FRAG {:.2}M", vtx_invoc / 1000.0, frag_invoc / 1_000_000.0)
            } else {
                "PIPE N/A".to_string()
            };
            **text = format!("RND CPU {:.2}ms  |  GPU {}  |  {}", cpu_ms, gpu_str, pipe_str);
        } else if node.display != Display::None {
            node.display = Display::None;
        }
    }
}


#[derive(Resource, Default)]
struct FixedSoldierTransformHistory {
    prev_feet: Vec3,
    curr_feet: Vec3,
    initialized: bool,
}

fn client_reconcile_fixed_system(
    config: Res<GameConfig>,
    prediction: Res<ClientPhysicsPredictionState>,
    mut soldier_phys_q: Query<&mut Transform, With<PhysicsSoldier>>,
) {
    let Some(auth_feet) = prediction.latest_authoritative_feet_pos else {
        return;
    };
    if let Ok(mut phys_tf) = soldier_phys_q.single_mut() {
        reconcile_soldier_physics_pos(
            &mut phys_tf,
            auth_feet,
            prediction.latest_hero_scale,
            &config,
        );
    }
}

fn record_soldier_fixed_transform_system(
    config: Res<GameConfig>,
    hero_hud: Res<LatestHeroSnapshot>,
    mut history: ResMut<FixedSoldierTransformHistory>,
    soldier_phys_q: Query<&Transform, With<PhysicsSoldier>>,
) {
    let Ok(phys_tf) = soldier_phys_q.single() else {
        return;
    };
    let hero_scale = hero_hud.0.hero_scale;
    let feet = Vec3::new(
        phys_tf.translation.x,
        phys_tf.translation.y - config.physics.soldier_capsule_center_y * hero_scale,
        phys_tf.translation.z,
    );
    if !history.initialized {
        history.prev_feet = feet;
        history.curr_feet = feet;
        history.initialized = true;
    } else {
        history.prev_feet = history.curr_feet;
        history.curr_feet = feet;
    }
}

fn sync_shop_context_and_network_system(
    match_flow: Res<ClientMatchFlow>,
    chat_state: Res<ChatUiState>,
    hero_hud: Res<LatestHeroSnapshot>,
    render_state: Res<ClientRenderState>,
    inspected: Res<InspectedUnit>,
    latest_remotes: Res<LatestRemotePlayers>,
    latest_couriers: Res<LatestCouriers>,
    mut ctx: ResMut<ShopContextSnapshot>,
    mut outgoing: ResMut<ShopOutgoingQueue>,
    mut net: ResMut<ClientNetwork>,
) {
    let in_game = match_flow.is_in_game();
    let (insp_inv, insp_ro) = match *inspected {
        InspectedUnit::OwnHero | InspectedUnit::OwnCourier => (None, false),
        InspectedUnit::RemoteHero(slot) => (
            latest_remotes.0.iter().find(|r| r.slot_index == slot).map(|r| r.inventory.clone()),
            true,
        ),
        InspectedUnit::EnemyCourier(slot) => (
            latest_couriers.0.iter().find(|c| c.owner_slot == slot).map(|c| c.inventory.clone()),
            true,
        ),
        InspectedUnit::Creep(_) | InspectedUnit::Turret(_) | InspectedUnit::Barracks(_) | InspectedUnit::Ancient(_) => {
            (None, false)
        }
    };
    if ctx.in_game != in_game
        || ctx.chat_open != chat_state.is_open
        || ctx.in_fountain != hero_hud.0.in_fountain
        || ctx.is_dead != render_state.is_dead
        || ctx.gold != hero_hud.0.gold
        || ctx.inventory != hero_hud.0.inventory
        || ctx.tp_slot != hero_hud.0.tp_slot
        || (ctx.teleport_cooldown_remaining > 0.0) != (hero_hud.0.teleport_cooldown_remaining > 0.0)
        || (ctx.teleport_cooldown_remaining - hero_hud.0.teleport_cooldown_remaining).abs() > 0.1
        || ctx.is_teleporting != hero_hud.0.is_teleporting
        || (ctx.shadow_blade_cooldown_remaining > 0.0) != (hero_hud.0.shadow_blade_cooldown_remaining > 0.0)
        || (ctx.shadow_blade_cooldown_remaining - hero_hud.0.shadow_blade_cooldown_remaining).abs() > 0.1
        || (ctx.reflect_armor_cooldown_remaining - hero_hud.0.reflect_armor_cooldown_remaining).abs() > 0.1
        || (ctx.bullet_immunity_cooldown_remaining - hero_hud.0.bullet_immunity_cooldown_remaining).abs() > 0.1
        || (ctx.null_pulse_cooldown_remaining - hero_hud.0.null_pulse_cooldown_remaining).abs() > 0.1
        || (ctx.sonar_reveal_cooldown_remaining - hero_hud.0.sonar_reveal_cooldown_remaining).abs() > 0.1
        || (ctx.kinetic_dash_cooldown_remaining - hero_hud.0.kinetic_dash_cooldown_remaining).abs() > 0.1
        || ctx.is_invisible != hero_hud.0.is_invisible
        || ctx.is_reflect_armor_active != hero_hud.0.is_reflect_armor_active
        || ctx.is_bullet_immune != hero_hud.0.is_bullet_immune
        || ctx.active_buffs != hero_hud.0.active_buffs
        || (ctx.courier_hp - hero_hud.0.courier_hp).abs() > 0.1
        || (ctx.courier_max_hp - hero_hud.0.courier_max_hp).abs() > 0.1
        || ctx.courier_is_dead != hero_hud.0.courier_is_dead
        || (ctx.courier_respawn_remaining - hero_hud.0.courier_respawn_remaining).abs() > 0.2
        || ctx.courier_order != hero_hud.0.courier_order
        || ctx.courier_in_fountain != hero_hud.0.courier_in_fountain
        || ctx.courier_inventory != hero_hud.0.courier_inventory
        || ctx.stash != hero_hud.0.stash
        || ctx.shop_notice_seq != hero_hud.0.shop_notice_seq
        || ctx.inspected_inventory != insp_inv
        || ctx.inspected_is_read_only != insp_ro
    {
        ctx.in_game = in_game;
        ctx.chat_open = chat_state.is_open;
        ctx.in_fountain = hero_hud.0.in_fountain;
        ctx.is_dead = render_state.is_dead;
        ctx.gold = hero_hud.0.gold;
        ctx.inventory = hero_hud.0.inventory.clone();
        ctx.tp_slot = hero_hud.0.tp_slot.clone();
        ctx.teleport_cooldown_remaining = hero_hud.0.teleport_cooldown_remaining;
        ctx.is_teleporting = hero_hud.0.is_teleporting;
        ctx.teleport_progress = hero_hud.0.teleport_progress;
        ctx.shadow_blade_cooldown_remaining = hero_hud.0.shadow_blade_cooldown_remaining;
        ctx.reflect_armor_cooldown_remaining = hero_hud.0.reflect_armor_cooldown_remaining;
        ctx.bullet_immunity_cooldown_remaining = hero_hud.0.bullet_immunity_cooldown_remaining;
        ctx.null_pulse_cooldown_remaining = hero_hud.0.null_pulse_cooldown_remaining;
        ctx.sonar_reveal_cooldown_remaining = hero_hud.0.sonar_reveal_cooldown_remaining;
        ctx.kinetic_dash_cooldown_remaining = hero_hud.0.kinetic_dash_cooldown_remaining;
        ctx.is_invisible = hero_hud.0.is_invisible;
        ctx.is_reflect_armor_active = hero_hud.0.is_reflect_armor_active;
        ctx.is_bullet_immune = hero_hud.0.is_bullet_immune;
        ctx.active_buffs = hero_hud.0.active_buffs.clone();
        ctx.courier_hp = hero_hud.0.courier_hp;
        ctx.courier_max_hp = hero_hud.0.courier_max_hp;
        ctx.courier_is_dead = hero_hud.0.courier_is_dead;
        ctx.courier_respawn_remaining = hero_hud.0.courier_respawn_remaining;
        ctx.courier_order = hero_hud.0.courier_order;
        ctx.courier_in_fountain = hero_hud.0.courier_in_fountain;
        ctx.courier_inventory = hero_hud.0.courier_inventory.clone();
        ctx.stash = hero_hud.0.stash.clone();
        ctx.shop_notice_seq = hero_hud.0.shop_notice_seq;
        ctx.shop_notice_text = hero_hud.0.shop_notice_text.clone();
        ctx.shop_notice_is_error = hero_hud.0.shop_notice_is_error;
        ctx.inspected_inventory = insp_inv;
        ctx.inspected_is_read_only = insp_ro;
    }

    if net.client.is_connected() && !outgoing.0.is_empty() {
        for msg in outgoing.0.drain(..) {
            if let Ok(bytes) = bincode::serialize(&msg) {
                net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
            }
        }
    }
}


#[derive(Component)]
struct CourierVisualEntity {
    owner_slot: usize,
    model_path: String,
}

#[derive(Component)]
struct CourierOverheadBar {
    owner_slot: usize,
}

#[derive(Component)]
struct CourierOverheadFill {
    owner_slot: usize,
}

#[allow(clippy::too_many_arguments)]
fn sync_couriers_system(
    mut commands: Commands,
    time: Res<Time>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    latest_couriers: Res<LatestCouriers>,
    mut existing_q: Query<(Entity, &CourierVisualEntity, &mut Transform, &mut Visibility)>,
) {
    let t_secs = time.elapsed_secs();
    let mut seen = std::collections::HashSet::new();

    for c in &latest_couriers.0 {
        seen.insert(c.owner_slot);
        let mut found = false;
        for (ent, vis_comp, mut tf, mut vis) in &mut existing_q {
            if vis_comp.owner_slot == c.owner_slot {
                if vis_comp.model_path != c.model_path {
                    safe_despawn(&mut commands, ent);
                    continue;
                }
                found = true;
                let desired_vis = if c.is_visible && !c.is_dead {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
                if *vis != desired_vis {
                    *vis = desired_vis;
                }
                let hover_offset = (t_secs * 4.2 + c.owner_slot as f32).sin() * 0.18;
                let target_pos = c.pos + Vec3::Y * hover_offset;
                let alpha = 1.0 - (-18.0 * time.delta_secs()).exp();
                tf.translation = tf.translation.lerp(target_pos, alpha);
                if c.facing_dir.length_squared() > 0.01 {
                    let look_target = tf.translation + Vec3::new(c.facing_dir.x, 0.0, c.facing_dir.z);
                    tf.look_at(look_target, Vec3::Y);
                }
                break;
            }
        }

        if !found {
            let team_color = if c.team == TeamId::Dawn {
                Color::srgb(0.25, 0.85, 1.0)
            } else {
                Color::srgb(1.0, 0.42, 0.25)
            };
            let _ = (&mut meshes, &mut materials, team_color);
            commands.spawn((
                CourierVisualEntity {
                    owner_slot: c.owner_slot,
                    model_path: c.model_path.clone(),
                },
                WorldAssetRoot(
                    asset_server.load(GltfAssetLabel::Scene(0).from_asset(c.model_path.clone())),
                ),
                Transform::from_translation(c.pos).with_scale(Vec3::splat(c.scale)),
                if c.is_visible && !c.is_dead {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
            ));
        }
    }

    for (ent, vis_comp, _, _) in &existing_q {
        if !seen.contains(&vis_comp.owner_slot) {
            safe_despawn(&mut commands, ent);
        }
    }
}

fn update_overhead_courier_bars_system(
    mut commands: Commands,
    match_flow: Res<ClientMatchFlow>,
    latest_couriers: Res<LatestCouriers>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut bar_q: Query<(Entity, &CourierOverheadBar, &mut Node)>,
    mut fill_q: Query<(&CourierOverheadFill, &mut Node, &mut BackgroundColor), Without<CourierOverheadBar>>,
) {
    let Ok((camera, cam_gt)) = cam_q.single() else {
        return;
    };
    let my_slot = match_flow.your_slot;
    let my_team = match_flow
        .your_slot
        .and_then(|s| match_flow.snapshot.as_ref().and_then(|sn| sn.players.get(s)))
        .map(|p| p.team);

    let mut active_slots = std::collections::HashSet::new();

    for c in &latest_couriers.0 {
        if !c.is_visible || c.is_dead {
            continue;
        }
        let world_pos = c.pos + Vec3::Y * 1.25;
        let Ok(screen_pos) = camera.world_to_viewport(cam_gt, world_pos) else {
            continue;
        };
        active_slots.insert(c.owner_slot);

        let bar_w = 54.0;
        let ratio = (c.hp / c.max_hp.max(1.0)).clamp(0.0, 1.0);
        let fill_color = if Some(c.owner_slot) == my_slot {
            Color::srgb(0.30, 0.92, 1.0)
        } else if Some(c.team) == my_team {
            Color::srgb(0.28, 0.90, 0.45)
        } else {
            Color::srgb(0.96, 0.30, 0.30)
        };

        let mut exists = false;
        for (_, bar, mut node) in &mut bar_q {
            if bar.owner_slot == c.owner_slot {
                exists = true;
                node.left = px(screen_pos.x - bar_w * 0.5);
                node.top = px(screen_pos.y - 10.0);
                break;
            }
        }
        for (fill, mut fnode, mut fbg) in &mut fill_q {
            if fill.owner_slot == c.owner_slot {
                fnode.width = percent(ratio * 100.0);
                fbg.0 = fill_color;
            }
        }

        if !exists {
            commands
                .spawn((
                    CourierOverheadBar { owner_slot: c.owner_slot },
                    Pickable::IGNORE,
                    GlobalZIndex(120),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(screen_pos.x - bar_w * 0.5),
                        top: px(screen_pos.y - 10.0),
                        width: px(bar_w),
                        height: px(7.0),
                        border: UiRect::all(px(1.0)),
                        border_radius: BorderRadius::all(px(2.0)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.05, 0.08, 0.12, 0.95)),
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.85)),
                ))
                .with_children(|p| {
                    p.spawn((
                        CourierOverheadFill { owner_slot: c.owner_slot },
                        Pickable::IGNORE,
                        Node {
                            width: percent(ratio * 100.0),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(fill_color),
                    ));
                });
        }
    }

    for (ent, bar, _) in &bar_q {
        if !active_slots.contains(&bar.owner_slot) {
            safe_despawn(&mut commands, ent);
        }
    }
}

#[derive(Component)]
struct MinimapRemoteHeroDot {
    slot_index: usize,
}

#[derive(Component)]
struct MinimapCourierDot {
    owner_slot: usize,
}

#[derive(Resource, Clone, PartialEq, Eq, Debug, Default)]
enum InspectedUnit {
    #[default]
    OwnHero,
    OwnCourier,
    RemoteHero(usize),
    EnemyCourier(usize),
    Creep(u64),
    Turret(usize),
    Barracks(usize),
    Ancient(usize),
}

#[derive(Resource, Default)]
struct HeroClickMoveTarget(Option<Vec3>);

#[derive(SystemParam)]
struct HudInspectParams<'w> {
    courier_ctrl: Res<'w, CourierControlState>,
    inspected: Res<'w, InspectedUnit>,
    latest_couriers: Res<'w, LatestCouriers>,
    latest_remotes: Res<'w, LatestRemotePlayers>,
    latest_creeps: Res<'w, LatestCreeps>,
    latest_turrets: Res<'w, LatestTurrets>,
    latest_barracks: Res<'w, LatestBarracks>,
    latest_ancients: Res<'w, LatestAncients>,
}

fn ray_point_distance(ray_origin: Vec3, ray_dir: Vec3, point: Vec3) -> (f32, f32) {
    let to_p = point - ray_origin;
    let t = to_p.dot(ray_dir).max(0.0);
    let closest = ray_origin + ray_dir * t;
    (closest.distance(point), t)
}

#[derive(Component)]
struct MoveClickArrow {
    center: Vec3,
    dir: Vec3,
    elapsed: f32,
    duration: f32,
}

fn spawn_green_move_arrows(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    center: Vec3,
) {
    let arrow_mesh = meshes.add(Cuboid::new(0.22, 0.08, 0.55));
    let arrow_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 1.0, 0.42),
        emissive: LinearRgba::rgb(0.30, 3.2, 0.85),
        unlit: true,
        ..default()
    });
    for i in 0..3 {
        let angle = (i as f32) * (std::f32::consts::TAU / 3.0);
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        let start_pos = center + dir * 1.15 + Vec3::Y * 0.16;
        let mut tf = Transform::from_translation(start_pos);
        tf.look_at(center + Vec3::Y * 0.16, Vec3::Y);
        commands.spawn((
            MoveClickArrow {
                center: center + Vec3::Y * 0.16,
                dir,
                elapsed: 0.0,
                duration: 0.42,
            },
            Mesh3d(arrow_mesh.clone()),
            MeshMaterial3d(arrow_mat.clone()),
            tf,
        ));
    }
}

fn animate_move_click_arrows_system(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut MoveClickArrow, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (ent, mut arrow, mut tf) in &mut q {
        arrow.elapsed += dt;
        let p = (arrow.elapsed / arrow.duration).clamp(0.0, 1.0);
        if p >= 1.0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let dist = 1.15 * (1.0 - p);
        tf.translation = arrow.center + arrow.dir * dist;
        tf.scale = Vec3::splat(1.0 - p * 0.65);
    }
}

#[derive(Component)]
struct AllyHoverRing;

#[allow(clippy::too_many_arguments)]
fn hover_ally_highlight_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    latest_couriers: Res<LatestCouriers>,
    latest_remotes: Res<LatestRemotePlayers>,
    latest_creeps: Res<LatestCreeps>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut ring_q: Query<(&mut Transform, &mut Visibility), With<AllyHoverRing>>,
) {
    if !match_flow.is_in_game() {
        for (_, mut v) in &mut ring_q {
            *v = Visibility::Hidden;
        }
        return;
    }
    let my_team = hero_hud.0.team;
    let hovered_pos: Option<(Vec3, f32)> = (|| {
        let window = window_q.single().ok()?;
        let cursor_pos = window.cursor_position()?;
        let (camera, cam_gt) = cam_q.single().ok()?;
        let ray = camera.viewport_to_world(cam_gt, cursor_pos).ok()?;
        let rd = *ray.direction;

        for c in &latest_couriers.0 {
            if c.is_visible && !c.is_dead && c.team == my_team && ray_point_distance(ray.origin, rd, c.pos).0 <= 2.2 {
                return Some((Vec3::new(c.pos.x, c.pos.y - 0.3, c.pos.z), 1.3));
            }
        }
        for rp in &latest_remotes.0 {
            if rp.is_visible && !rp.is_dead && rp.team == my_team && ray_point_distance(ray.origin, rd, rp.pos + Vec3::Y * 1.0).0 <= 1.25 {
                return Some((rp.pos + Vec3::Y * 0.12, 1.1));
            }
        }
        for cr in &latest_creeps.0 {
            if cr.is_visible && !cr.is_dead && cr.team == my_team && ray_point_distance(ray.origin, rd, cr.pos + Vec3::Y * 0.8).0 <= 1.15 {
                return Some((cr.pos + Vec3::Y * 0.10, 0.9));
            }
        }
        for td in &config.map.turrets {
            if td.team == my_team && ray_point_distance(ray.origin, rd, td.model_transform.location_vec() + Vec3::Y * 2.5).0 <= 3.2 {
                return Some((td.model_transform.location_vec() + Vec3::Y * 0.15, 2.8));
            }
        }
        for bd in &config.map.barracks {
            if bd.team == my_team && ray_point_distance(ray.origin, rd, bd.model_transform.location_vec() + Vec3::Y * 1.8).0 <= 3.5 {
                return Some((bd.model_transform.location_vec() + Vec3::Y * 0.15, 3.2));
            }
        }
        for ad in &config.map.ancients {
            if ad.team == my_team && ray_point_distance(ray.origin, rd, ad.model_transform.location_vec() + Vec3::Y * 2.5).0 <= 4.5 {
                return Some((ad.model_transform.location_vec() + Vec3::Y * 0.15, 4.2));
            }
        }
        None
    })();

    if let Ok((mut tf, mut vis)) = ring_q.single_mut() {
        if let Some((pos, scale)) = hovered_pos {
            tf.translation = pos;
            tf.scale = Vec3::new(scale, 1.0, scale);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    } else {
        let mesh = meshes.add(Torus::new(0.85, 1.0));
        let mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.25, 0.95, 0.72),
            emissive: LinearRgba::rgb(0.35, 2.4, 1.6),
            unlit: true,
            ..default()
        });
        commands.spawn((
            AllyHoverRing,
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

#[derive(SystemParam)]
struct ManualMoveQueries<'w> {
    latest_couriers: Res<'w, LatestCouriers>,
    latest_remotes: Res<'w, LatestRemotePlayers>,
    latest_creeps: Res<'w, LatestCreeps>,
    latest_turrets: Res<'w, LatestTurrets>,
    latest_barracks: Res<'w, LatestBarracks>,
    latest_ancients: Res<'w, LatestAncients>,
}

#[derive(SystemParam)]
struct ManualMoveUiGuards<'w> {
    shop_ui: Res<'w, ShopUiState>,
    settings_ui: Res<'w, SettingsUiState>,
    chat_state: Res<'w, ChatUiState>,
    camera_control: Res<'w, CameraControlState>,
    render_state: Res<'w, ClientRenderState>,
    physics_world: Res<'w, CustomPhysicsWorld>,
}

#[derive(Resource, Default)]
struct RightClickDragBoxState {
    active: bool,
    is_dragging: bool,
    start_pos: Vec2,
    current_pos: Vec2,
}

#[derive(Component)]
struct RightClickSelectionBoxUi;

/// انتخاب بهترین موجودیت (هیرو، کوریر، تاور، باراکس، انشنت یا کریپ) درون کادر مستطیلی آبی انتخاب
fn find_best_unit_in_selection_box(
    min_pt: Vec2,
    max_pt: Vec2,
    camera: &Camera,
    cam_gt: &GlobalTransform,
    config: &GameConfig,
    q: &ManualMoveQueries,
    own_hero_pos: Vec3,
    my_slot: Option<usize>,
) -> Option<InspectedUnit> {
    let center = (min_pt + max_pt) * 0.5;
    let mut best: Option<(u8, f32, InspectedUnit)> = None;

    let mut consider = |priority: u8, world_points: &[Vec3], unit: InspectedUnit| {
        for &wp in world_points {
            if let Ok(sp) = camera.world_to_viewport(cam_gt, wp) {
                if sp.x >= min_pt.x && sp.x <= max_pt.x && sp.y >= min_pt.y && sp.y <= max_pt.y {
                    let dist_sq = sp.distance_squared(center);
                    let replace = match &best {
                        None => true,
                        Some((bp, bd, _)) => priority < *bp || (priority == *bp && dist_sq < *bd),
                    };
                    if replace {
                        best = Some((priority, dist_sq, unit));
                    }
                    break;
                }
            }
        }
    };

    // اولویت ۰: هیروهای دیگر (دشمن و هم‌تیمی)
    for rp in &q.latest_remotes.0 {
        if rp.is_visible {
            consider(
                0,
                &[rp.pos, rp.pos + Vec3::Y * 1.1],
                InspectedUnit::RemoteHero(rp.slot_index),
            );
        }
    }
    // اولویت ۱: هیروی خود بازیکن
    consider(
        1,
        &[own_hero_pos, own_hero_pos + Vec3::Y * 1.1],
        InspectedUnit::OwnHero,
    );
    // اولویت ۲: کوریرها
    for c in &q.latest_couriers.0 {
        if !c.is_visible || c.is_dead {
            continue;
        }
        let u = if Some(c.owner_slot) == my_slot {
            InspectedUnit::OwnCourier
        } else {
            InspectedUnit::EnemyCourier(c.owner_slot)
        };
        consider(2, &[c.pos, c.pos + Vec3::Y * 0.8], u);
    }
    // اولویت ۳: تاورها
    for (idx, td) in config.map.turrets.iter().enumerate() {
        if q.latest_turrets.0.get(idx).is_some_and(|t| !t.is_dead) {
            let p = td.model_transform.location_vec();
            consider(3, &[p, p + Vec3::Y * 2.5], InspectedUnit::Turret(idx));
        }
    }
    // اولویت ۴: باراکس‌ها
    for (idx, bd) in config.map.barracks.iter().enumerate() {
        if q.latest_barracks.0.get(idx).is_some_and(|b| !b.is_dead) {
            let p = bd.model_transform.location_vec();
            consider(4, &[p, p + Vec3::Y * 1.8], InspectedUnit::Barracks(idx));
        }
    }
    // اولویت ۵: انشنت‌ها
    for (idx, ad) in config.map.ancients.iter().enumerate() {
        if q.latest_ancients.0.get(idx).is_some_and(|a| !a.is_dead) {
            let p = ad.model_transform.location_vec();
            consider(5, &[p, p + Vec3::Y * 2.5], InspectedUnit::Ancient(idx));
        }
    }
    // اولویت ۶: سربازان لاین و کمپ‌های جنگل
    for cr in &q.latest_creeps.0 {
        if cr.is_visible && !cr.is_dead {
            consider(6, &[cr.pos, cr.pos + Vec3::Y * 0.8], InspectedUnit::Creep(cr.id));
        }
    }

    best.map(|(_, _, u)| u)
}

#[derive(Resource, Default)]
struct PendingSimorghPickup(Option<u64>);

#[derive(SystemParam)]
struct RightClickBoxInputParams<'w, 's> {
    drag_box: ResMut<'w, RightClickDragBoxState>,
    box_ui_q: Query<'w, 's, (&'static mut Node, &'static mut Visibility), With<RightClickSelectionBoxUi>>,
    window_q: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cam_q: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MobaCamera>>,
    map_obj_q: Query<'w, 's, &'static MapObjectId>,
    demo_session: ResMut<'w, demo_client::ActiveDemoSession>,
    items_cfg: Res<'w, ItemsConfig>,
    pending_simorgh: ResMut<'w, PendingSimorghPickup>,
}

#[allow(clippy::too_many_arguments)]
fn courier_manual_move_input_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    guards: ManualMoveUiGuards,
    q: ManualMoveQueries,
    mut courier_ctrl: ResMut<CourierControlState>,
    mut inspected: ResMut<InspectedUnit>,
    mut hero_move_target: ResMut<HeroClickMoveTarget>,
    mut rbox: RightClickBoxInputParams,
    mut grenade_preview: ResMut<GrenadePreviewState>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut outgoing: ResMut<ShopOutgoingQueue>,
) {
    let drag_box = &mut rbox.drag_box;
    let box_ui_q = &mut rbox.box_ui_q;
    let window_q = &rbox.window_q;
    let cam_q = &rbox.cam_q;
    let map_obj_q = &rbox.map_obj_q;
    let blocked_by_ui = !match_flow.is_in_game()
        || guards.shop_ui.is_open
        || guards.shop_ui.is_pointer_over_hud_ui
        || guards.shop_ui.pending_sell_slot.is_some()
        || guards.shop_ui.is_dragging_item
        || guards.settings_ui.is_open
        || guards.chat_state.is_open
        || guards.camera_control.is_pointer_over_minimap
        || guards.camera_control.is_dragging_minimap
        || rbox.demo_session.is_pointer_over_panel;

    // ساخت تنبل (Lazy) کادر مستطیلی آبی انتخاب مشابه ویندوز و Dota 2
    if box_ui_q.is_empty() && match_flow.is_in_game() {
        commands.spawn((
            RightClickSelectionBoxUi,
            Pickable::IGNORE,
            GlobalZIndex(205),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: px(0.0),
                height: px(0.0),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(2.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.18, 0.58, 1.0, 0.22)),
            BorderColor::all(Color::srgba(0.36, 0.80, 1.0, 0.94)),
        ));
    }

    let blocked_by_grenade_preview =
        grenade_preview.active || grenade_preview.suppress_right_click_this_frame;
    if grenade_preview.suppress_right_click_this_frame && !mouse.pressed(MouseButton::Right) {
        grenade_preview.suppress_right_click_this_frame = false;
    }
    if blocked_by_ui || blocked_by_grenade_preview {
        if drag_box.active {
            drag_box.active = false;
            drag_box.is_dragging = false;
            if let Ok((_, mut vis)) = box_ui_q.single_mut() {
                *vis = Visibility::Hidden;
            }
        }
        return;
    }

    let Ok(window) = window_q.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        if drag_box.active && !mouse.pressed(MouseButton::Right) {
            drag_box.active = false;
            drag_box.is_dragging = false;
            if let Ok((_, mut vis)) = box_ui_q.single_mut() {
                *vis = Visibility::Hidden;
            }
        }
        return;
    };
    let Ok((camera, cam_gt)) = cam_q.single() else {
        return;
    };
    let my_slot = match_flow.your_slot;

    // ۱. شروع نگه داشتن کلیک راست
    if mouse.just_pressed(MouseButton::Right) {
        drag_box.active = true;
        drag_box.is_dragging = false;
        drag_box.start_pos = cursor_pos;
        drag_box.current_pos = cursor_pos;
        if let Ok((_, mut vis)) = box_ui_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        return;
    }

    // ۲. کشیدن موس هنگام نگه داشتن کلیک راست -> نمایش کادر آبی + هاور زنده روی موجودیت‌ها
    if drag_box.active && mouse.pressed(MouseButton::Right) {
        drag_box.current_pos = cursor_pos;
        let drag_dist = drag_box.current_pos.distance(drag_box.start_pos);
        if drag_dist >= 8.0 {
            drag_box.is_dragging = true;
            let min_pt = drag_box.start_pos.min(drag_box.current_pos);
            let max_pt = drag_box.start_pos.max(drag_box.current_pos);
            if let Ok((mut node, mut vis)) = box_ui_q.single_mut() {
                node.left = px(min_pt.x);
                node.top = px(min_pt.y);
                node.width = px((max_pt.x - min_pt.x).max(1.0));
                node.height = px((max_pt.y - min_pt.y).max(1.0));
                *vis = Visibility::Visible;
            }
            if let Some(best_unit) = find_best_unit_in_selection_box(
                min_pt,
                max_pt,
                camera,
                cam_gt,
                &config,
                &q,
                guards.render_state.soldier_pos,
                my_slot,
            ) {
                courier_ctrl.selected = best_unit == InspectedUnit::OwnCourier;
                *inspected = best_unit;
            }
        }
        return;
    }

    // ۳. رها کردن کلیک راست
    if !drag_box.active {
        return;
    }
    let was_dragging = drag_box.is_dragging;
    let min_pt = drag_box.start_pos.min(cursor_pos);
    let max_pt = drag_box.start_pos.max(cursor_pos);
    drag_box.active = false;
    drag_box.is_dragging = false;
    if let Ok((_, mut vis)) = box_ui_q.single_mut() {
        *vis = Visibility::Hidden;
    }

    if was_dragging {
        if let Some(best_unit) = find_best_unit_in_selection_box(
            min_pt,
            max_pt,
            camera,
            cam_gt,
            &config,
            &q,
            guards.render_state.soldier_pos,
            my_slot,
        ) {
            if rbox.demo_session.is_active {
                if let InspectedUnit::RemoteHero(target_slot) = best_unit {
                    if let Some(cur_t) = hero_move_target.0 {
                        let old_ctrl = rbox.demo_session.controlled_slot;
                        rbox.demo_session.slot_move_targets.insert(old_ctrl, cur_t);
                    }
                    if rbox.demo_session.switch_control_to_slot(target_slot, &mut outgoing) {
                        hero_move_target.0 = rbox
                            .demo_session
                            .pending_hero_move_target_sync
                            .take()
                            .flatten();
                        courier_ctrl.selected = false;
                        *inspected = InspectedUnit::OwnHero;
                        return;
                    }
                }
            }
            courier_ctrl.selected = best_unit == InspectedUnit::OwnCourier;
            *inspected = best_unit;
        }
        return;
    }
    let Ok(ray) = camera.viewport_to_world(cam_gt, cursor_pos) else {
        return;
    };
    let ray_dir = *ray.direction;

    // کلیک راست روی آیتم پر سیمرغ روی زمین (در صورت فاصله کم بلافاصله برمی‌دارد؛ در غیر این صورت به سمت آن می‌رود و برمی‌دارد)
    if let Some(ref drop) = guards.render_state.simorgh_feather_drop {
        if drop.is_visible && !guards.render_state.is_dead {
            let sf = &rbox.items_cfg.simorgh_feather;
            let drop_center = drop.pos + Vec3::Y * sf.drop_hover_height;
            if ray_point_distance(ray.origin, ray_dir, drop_center).0 <= sf.drop_click_radius {
                let d_xz = Vec2::new(
                    guards.render_state.soldier_pos.x - drop.pos.x,
                    guards.render_state.soldier_pos.z - drop.pos.z,
                )
                .length();
                if d_xz <= sf.pickup_radius {
                    outgoing.0.push(ClientLobbyMessage::PickupSimorghFeather { drop_id: drop.id });
                    rbox.pending_simorgh.0 = None;
                } else {
                    courier_ctrl.selected = false;
                    *inspected = InspectedUnit::OwnHero;
                    hero_move_target.0 = Some(drop.pos);
                    rbox.pending_simorgh.0 = Some(drop.id);
                    if rbox.demo_session.is_active {
                        let ctrl = rbox.demo_session.controlled_slot;
                        rbox.demo_session.slot_move_targets.insert(ctrl, drop.pos);
                        outgoing.0.push(ClientLobbyMessage::DemoCommand(
                            moba_shared::DemoCommand::SetSlotMoveTarget {
                                slot_index: ctrl,
                                target: Some(drop.pos),
                            },
                        ));
                    }
                }
                return;
            }
        }
    }

    for c in &q.latest_couriers.0 {
        if !c.is_visible || c.is_dead {
            continue;
        }
        if ray_point_distance(ray.origin, ray_dir, c.pos).0 <= 2.2 {
            if Some(c.owner_slot) == my_slot {
                courier_ctrl.selected = true;
                *inspected = InspectedUnit::OwnCourier;
            } else {
                *inspected = InspectedUnit::EnemyCourier(c.owner_slot);
            }
            return;
        }
    }

    if !courier_ctrl.selected {
        for rp in &q.latest_remotes.0 {
            if rp.is_visible && ray_point_distance(ray.origin, ray_dir, rp.pos + Vec3::Y * 1.0).0 <= 1.25 {
                if rbox.demo_session.is_active {
                    if let Some(cur_t) = hero_move_target.0 {
                        let old_ctrl = rbox.demo_session.controlled_slot;
                        rbox.demo_session.slot_move_targets.insert(old_ctrl, cur_t);
                    }
                    if rbox.demo_session.switch_control_to_slot(rp.slot_index, &mut outgoing) {
                        hero_move_target.0 = rbox
                            .demo_session
                            .pending_hero_move_target_sync
                            .take()
                            .flatten();
                        *inspected = InspectedUnit::OwnHero;
                        return;
                    }
                }
                *inspected = InspectedUnit::RemoteHero(rp.slot_index);
                return;
            }
        }
        for cr in &q.latest_creeps.0 {
            if cr.is_visible && !cr.is_dead && ray_point_distance(ray.origin, ray_dir, cr.pos + Vec3::Y * 0.8).0 <= 1.15 {
                *inspected = InspectedUnit::Creep(cr.id);
                return;
            }
        }
        for (idx, td) in config.map.turrets.iter().enumerate() {
            if q.latest_turrets.0.get(idx).is_some_and(|t| !t.is_dead)
                && ray_point_distance(ray.origin, ray_dir, td.model_transform.location_vec() + Vec3::Y * 2.5).0 <= 3.2
            {
                *inspected = InspectedUnit::Turret(idx);
                return;
            }
        }
        for (idx, bd) in config.map.barracks.iter().enumerate() {
            if q.latest_barracks.0.get(idx).is_some_and(|b| !b.is_dead)
                && ray_point_distance(ray.origin, ray_dir, bd.model_transform.location_vec() + Vec3::Y * 1.8).0 <= 3.5
            {
                *inspected = InspectedUnit::Barracks(idx);
                return;
            }
        }
        for (idx, ad) in config.map.ancients.iter().enumerate() {
            if q.latest_ancients.0.get(idx).is_some_and(|a| !a.is_dead)
                && ray_point_distance(ray.origin, ray_dir, ad.model_transform.location_vec() + Vec3::Y * 2.5).0 <= 4.5
            {
                *inspected = InspectedUnit::Ancient(idx);
                return;
            }
        }
    }

    let hero_in_pit = is_point_in_roshan_pit_circle(
        &config.map.roshan_pit,
        guards.render_state.soldier_pos.x,
        guards.render_state.soldier_pos.z,
        config.map.roshan_pit.outer_radius,
    );
    let pit_wall_prefix = format!("{}_wall_", config.map.roshan_pit.id);

    let terrain_hit = guards
        .physics_world
        .cast_ray(
            ray.origin,
            ray_dir,
            400.0,
            soldier_collision_groups(),
            |ent| {
                if let Ok(obj) = map_obj_q.get(ent) {
                    if hero_in_pit && obj.0.starts_with(&pit_wall_prefix) {
                        return false;
                    }
                }
                true
            },
        )
        .map(|(_, hit)| {
            if let Some((water_y, _)) = moba_shared::sample_water_surface_at(&config, hit.point) {
                Vec3::new(hit.point.x, water_y, hit.point.z)
            } else {
                hit.point
            }
        })
        .or_else(|| {
            if ray_dir.y.abs() > 1e-4 {
                let t = (guards.render_state.soldier_pos.y - ray.origin.y) / ray_dir.y;
                (t > 0.0).then(|| ray.origin + ray_dir * t)
            } else {
                None
            }
        });

    if let Some(hit_world) = terrain_hit {
        spawn_green_move_arrows(&mut commands, &mut meshes, &mut materials, hit_world);
        if courier_ctrl.selected {
            outgoing.0.push(ClientLobbyMessage::CourierMoveTo { world_pos: hit_world });
        } else {
            *inspected = InspectedUnit::OwnHero;
            rbox.pending_simorgh.0 = None;
            hero_move_target.0 = Some(hit_world);
            if rbox.demo_session.is_active {
                let ctrl = rbox.demo_session.controlled_slot;
                rbox.demo_session.slot_move_targets.insert(ctrl, hit_world);
                outgoing.0.push(ClientLobbyMessage::DemoCommand(
                    moba_shared::DemoCommand::SetSlotMoveTarget {
                        slot_index: ctrl,
                        target: Some(hit_world),
                    },
                ));
            }
        }
    }
}

/// تشخیص هدف رهاسازی درگ و دراپ آیتم روی مدل سه‌بعدی کوریر یا هیرو در دنیای بازی (باگ ۵)
fn update_inventory_world_drop_target_system(
    match_flow: Res<ClientMatchFlow>,
    items_cfg: Res<ItemsConfig>,
    render_state: Res<ClientRenderState>,
    latest_couriers: Res<LatestCouriers>,
    mut drag_bridge: ResMut<InventoryDragDropBridge>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    cam_q: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    hero_hud_rel_q: Query<&RelativeCursorPosition, With<HeroHudRoot>>,
) {
    if !match_flow.is_in_game() || !drag_bridge.is_dragging {
        drag_bridge.hovered_world_target = None;
        return;
    }

    if drag_bridge.drag_source_is_courier {
        let over_hero_hud = hero_hud_rel_q.single().is_ok_and(|rel| {
            rel.normalized
                .is_some_and(|p| (-0.5..=0.5).contains(&p.x) && (-0.5..=0.5).contains(&p.y))
        });
        if over_hero_hud && !render_state.is_dead {
            drag_bridge.hovered_world_target = Some(WorldDropTarget::Hero);
            return;
        }
    }

    let Ok(window) = window_q.single() else {
        drag_bridge.hovered_world_target = None;
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        drag_bridge.hovered_world_target = None;
        return;
    };
    let Ok((camera, cam_gt)) = cam_q.single() else {
        drag_bridge.hovered_world_target = None;
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_gt, cursor_pos) else {
        drag_bridge.hovered_world_target = None;
        return;
    };
    let ray_dir = *ray.direction;

    if !drag_bridge.drag_source_is_courier {
        let my_slot = match_flow.your_slot;
        let hit_courier = latest_couriers.0.iter().any(|c| {
            Some(c.owner_slot) == my_slot
                && c.is_visible
                && !c.is_dead
                && ray_point_distance(ray.origin, ray_dir, c.pos).0
                    <= items_cfg.shop_ui.courier_world_drop_radius
        });
        drag_bridge.hovered_world_target = hit_courier.then_some(WorldDropTarget::Courier);
    } else if !render_state.is_dead {
        let hero_center = render_state.soldier_pos + Vec3::Y * 1.0;
        let hit_hero = ray_point_distance(ray.origin, ray_dir, hero_center).0
            <= items_cfg.shop_ui.hero_world_drop_radius;
        drag_bridge.hovered_world_target = hit_hero.then_some(WorldDropTarget::Hero);
    } else {
        drag_bridge.hovered_world_target = None;
    }
}

// -----------------------------------------------------------------------------
// پنل جدول امتیازات (Scoreboard با نگه داشتن کلید ` در سمت چپ صفحه)
// -----------------------------------------------------------------------------

#[derive(Resource, Default)]
struct LatestScoreboard(Vec<ScoreboardHeroInfo>);

#[derive(Component)]
struct ScoreboardRoot;

#[derive(Component)]
struct ScoreboardClockText;

#[derive(Component)]
struct ScoreboardTablesContainer;

#[derive(Resource, Default)]
struct ScoreboardRenderCache {
    was_open: bool,
    last_snapshot: Vec<ScoreboardHeroInfo>,
}

fn spawn_scoreboard_ui(commands: &mut Commands, config: &GameConfig) {
    commands.init_resource::<ScoreboardRenderCache>();
    let sb = &config.scoreboard;

    commands
        .spawn((
            ScoreboardRoot,
            Pickable::IGNORE,
            GlobalZIndex(220),
            Node {
                position_type: PositionType::Absolute,
                left: px(sb.panel_left_px),
                top: px(sb.panel_top_px),
                width: px(sb.panel_width_px),
                padding: UiRect::all(px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(10.0),
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(10.0)),
                display: Display::None,
                ..default()
            },
            BorderColor::all(Color::srgba(0.42, 0.58, 0.72, 0.85)),
            BackgroundColor(Color::srgba(0.03, 0.05, 0.09, 0.94)),
        ))
        .with_children(|root| {
            // هدر بالای پنل
            root.spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::bottom(px(4.0)),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new("MATCH SCOREBOARD  [`]"),
                    TextFont {
                        font_size: FontSize::Px(14.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.86, 0.45)),
                ));
                hdr.spawn((
                    ScoreboardClockText,
                    Text::new("00:00"),
                    TextFont {
                        font_size: FontSize::Px(13.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.86, 0.92, 0.98)),
                ));
            });

            // کانتینر دو جدول زیر هم (Dawn و Dusk)
            root.spawn((
                ScoreboardTablesContainer,
                Pickable::IGNORE,
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10.0),
                    ..default()
                },
            ));
        });
}

fn spawn_scoreboard_team_table(
    parent: &mut ChildSpawnerCommands,
    config: &GameConfig,
    items_cfg: &ItemsConfig,
    asset_server: &AssetServer,
    icon_cache: &mut ItemIconCache,
    team: TeamId,
    is_ally_team: bool,
    heroes: &[&ScoreboardHeroInfo],
) {
    let sb = &config.scoreboard;
    let (team_title, accent_col, header_bg, table_border) = match team {
        TeamId::Dawn => (
            if is_ally_team { "TEAM DAWN  [ALLIES]" } else { "TEAM DAWN  [ENEMIES]" },
            Color::srgb(0.20, 0.85, 0.56),
            Color::srgba(0.05, 0.18, 0.13, 0.92),
            Color::srgba(0.20, 0.72, 0.48, 0.60),
        ),
        TeamId::Dusk => (
            if is_ally_team { "TEAM DUSK  [ALLIES]" } else { "TEAM DUSK  [ENEMIES]" },
            Color::srgb(0.92, 0.28, 0.24),
            Color::srgba(0.20, 0.06, 0.07, 0.92),
            Color::srgba(0.82, 0.26, 0.24, 0.60),
        ),
        TeamId::Neutral => (
            "NEUTRAL",
            Color::srgb(0.70, 0.75, 0.80),
            Color::srgba(0.10, 0.12, 0.16, 0.92),
            Color::srgba(0.40, 0.45, 0.52, 0.60),
        ),
    };

    parent
        .spawn((
            Pickable::IGNORE,
            Node {
                width: percent(100),
                flex_direction: FlexDirection::Column,
                row_gap: px(4.0),
                padding: UiRect::all(px(8.0)),
                border: UiRect::all(px(1.0)),
                border_radius: BorderRadius::all(px(8.0)),
                ..default()
            },
            BorderColor::all(table_border),
            BackgroundColor(Color::srgba(0.05, 0.07, 0.11, 0.88)),
        ))
        .with_children(|table| {
            // هدر تیم + عنوان ستون‌ها
            table
                .spawn((
                    Node {
                        width: percent(100),
                        padding: UiRect::axes(px(8.0), px(5.0)),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(8.0),
                        border_radius: BorderRadius::all(px(5.0)),
                        ..default()
                    },
                    BackgroundColor(header_bg),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Node {
                            width: px(185.0),
                            ..default()
                        },
                    ))
                    .with_children(|c| {
                        c.spawn((
                            Text::new(team_title),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(accent_col),
                        ));
                    });

                    hdr.spawn(Node {
                        width: px(88.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn((
                            Text::new(if is_ally_team { "LVL / XP" } else { "LVL" }),
                            TextFont {
                                font_size: FontSize::Px(10.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.75, 0.82, 0.90)),
                        ));
                    });

                    hdr.spawn(Node {
                        width: px(86.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_children(|c| {
                        c.spawn((
                            Text::new("K / D / A"),
                            TextFont {
                                font_size: FontSize::Px(10.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.75, 0.82, 0.90)),
                        ));
                    });

                    if is_ally_team {
                        hdr.spawn(Node {
                            width: px(74.0),
                            justify_content: JustifyContent::Center,
                            ..default()
                        })
                        .with_children(|c| {
                            c.spawn((
                                Text::new("GOLD"),
                                TextFont {
                                    font_size: FontSize::Px(10.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.86, 0.32)),
                            ));
                        });

                        hdr.spawn(Node {
                            flex_grow: 1.0,
                            justify_content: JustifyContent::FlexStart,
                            ..default()
                        })
                        .with_children(|c| {
                            c.spawn((
                                Text::new("ITEMS"),
                                TextFont {
                                    font_size: FontSize::Px(10.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.75, 0.82, 0.90)),
                            ));
                        });
                    }
                });

            if heroes.is_empty() {
                table.spawn((
                    Text::new("No players in this team"),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.60, 0.66, 0.74, 0.75)),
                ));
                return;
            }

            // ردیف هر هیرو
            for h in heroes {
                let row_bg = if h.is_local_player {
                    Color::srgba(0.11, 0.16, 0.24, 0.95)
                } else {
                    Color::srgba(0.07, 0.09, 0.14, 0.86)
                };
                let row_border = if h.is_local_player {
                    Color::srgba(0.95, 0.78, 0.24, 0.72)
                } else {
                    Color::srgba(0.22, 0.28, 0.36, 0.45)
                };

                table
                    .spawn((
                        Node {
                            width: percent(100),
                            min_height: px(sb.row_height_px),
                            padding: UiRect::axes(px(8.0), px(4.0)),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(8.0),
                            border: UiRect::all(px(1.0)),
                            border_radius: BorderRadius::all(px(6.0)),
                            ..default()
                        },
                        BorderColor::all(row_border),
                        BackgroundColor(row_bg),
                    ))
                    .with_children(|row| {
                        // ستون ۱: عکس و نام هیرو
                        row.spawn(Node {
                            width: px(185.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(8.0),
                            ..default()
                        })
                        .with_children(|hero_col| {
                            let p_border = if h.is_disconnected {
                                Color::srgb(0.84, 0.20, 0.20)
                            } else if h.is_dead {
                                Color::srgb(0.40, 0.40, 0.44)
                            } else {
                                accent_col
                            };
                            hero_col
                                .spawn((
                                    Node {
                                        width: px(sb.portrait_width_px),
                                        height: px(sb.portrait_height_px),
                                        border: UiRect::all(px(1.5)),
                                        border_radius: BorderRadius::all(px(4.0)),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BorderColor::all(p_border),
                                    BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.95)),
                                ))
                                .with_children(|frame| {
                                    if custom_glb_exists(&h.portrait_path) {
                                        frame.spawn((
                                            ImageNode::new(asset_server.load(&h.portrait_path)),
                                            Node {
                                                width: percent(100),
                                                height: percent(100),
                                                ..default()
                                            },
                                        ));
                                    } else {
                                        frame.spawn((
                                            Text::new(hero_initials(&h.display_name)),
                                            TextFont {
                                                font_size: FontSize::Px(12.0),
                                                ..default()
                                            },
                                            TextColor(Color::WHITE),
                                        ));
                                    }
                                    if h.is_dead && h.respawn_remaining > 0.0 {
                                        frame.spawn((
                                            Node {
                                                position_type: PositionType::Absolute,
                                                width: percent(100),
                                                height: percent(100),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgba(0.04, 0.04, 0.06, 0.74)),
                                        ))
                                        .with_children(|ov| {
                                            ov.spawn((
                                                Text::new(format!("{}", h.respawn_remaining.ceil() as u32)),
                                                TextFont {
                                                    font_size: FontSize::Px(12.5),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(1.0, 0.35, 0.32)),
                                            ));
                                        });
                                    }
                                    if h.is_disconnected {
                                        frame.spawn((
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: px(0.0),
                                                width: percent(100),
                                                height: px(2.5),
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgb(0.98, 0.20, 0.20)),
                                        ));
                                    }
                                });

                            hero_col
                                .spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(1.0),
                                    ..default()
                                })
                                .with_children(|nm| {
                                    let name_col = if h.is_disconnected {
                                        Color::srgba(0.60, 0.62, 0.66, 0.85)
                                    } else if h.is_local_player {
                                        Color::srgb(1.0, 0.90, 0.42)
                                    } else {
                                        Color::srgb(0.94, 0.96, 1.0)
                                    };
                                    nm.spawn((
                                        Text::new(&h.display_name),
                                        TextFont {
                                            font_size: FontSize::Px(12.0),
                                            ..default()
                                        },
                                        TextColor(name_col),
                                    ));
                                    if h.is_local_player || h.is_disconnected {
                                        let sub = if h.is_disconnected {
                                            "DISCONNECTED"
                                        } else {
                                            "YOU"
                                        };
                                        let sub_col = if h.is_disconnected {
                                            Color::srgb(0.96, 0.34, 0.34)
                                        } else {
                                            Color::srgb(0.45, 0.90, 1.0)
                                        };
                                        nm.spawn((
                                            Text::new(sub),
                                            TextFont {
                                                font_size: FontSize::Px(9.0),
                                                ..default()
                                            },
                                            TextColor(sub_col),
                                        ));
                                    }
                                });
                        });

                        // ستون ۲: کپسول سطح و XP (برای هم‌تیمی‌ها دقیقاً مشابه کپسول پایین سمت چپ؛ برای دشمن فقط سطح فعلی)
                        row.spawn(Node {
                            width: px(88.0),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: px(2.0),
                            ..default()
                        })
                        .with_children(|lvl_col| {
                            if let Some(ref xp) = h.xp_info {
                                let ring_box = sb.level_ring_size_px;
                                let center_xy = ring_box * 0.5;
                                let arc_r = ring_box * 0.42;
                                let seg_size = (ring_box * 0.085).max(3.0);
                                let inner_d = ring_box * 0.62;
                                let seg_count = sb.xp_ring_segments;
                                let xp_frac = if h.level >= 25 || xp.xp_for_next_level == 0 {
                                    1.0
                                } else {
                                    (xp.xp_into_level as f32 / xp.xp_for_next_level as f32).clamp(0.0, 1.0)
                                };
                                let lit_count = (xp_frac * seg_count as f32).round() as usize;
                                let lit_col = Color::srgb(1.0, 0.84, 0.24);
                                let dim_col = Color::srgba(0.20, 0.24, 0.30, 0.65);

                                lvl_col
                                    .spawn(Node {
                                        width: px(ring_box),
                                        height: px(ring_box),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        ..default()
                                    })
                                    .with_children(|ring| {
                                        for i in 0..seg_count {
                                            let angle = -std::f32::consts::FRAC_PI_2
                                                + (i as f32) * (std::f32::consts::TAU / seg_count as f32);
                                            let sx = center_xy + angle.cos() * arc_r - seg_size * 0.5;
                                            let sy = center_xy + angle.sin() * arc_r - seg_size * 0.5;
                                            ring.spawn((
                                                Node {
                                                    position_type: PositionType::Absolute,
                                                    left: px(sx),
                                                    top: px(sy),
                                                    width: px(seg_size),
                                                    height: px(seg_size),
                                                    border_radius: BorderRadius::MAX,
                                                    ..default()
                                                },
                                                BackgroundColor(if i < lit_count { lit_col } else { dim_col }),
                                            ));
                                        }

                                        ring.spawn((
                                            Node {
                                                width: px(inner_d),
                                                height: px(inner_d),
                                                justify_content: JustifyContent::Center,
                                                align_items: AlignItems::Center,
                                                border: UiRect::all(px(1.8)),
                                                border_radius: BorderRadius::MAX,
                                                ..default()
                                            },
                                            BorderColor::all(Color::srgb(0.95, 0.78, 0.24)),
                                            BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.94)),
                                        ))
                                        .with_children(|inner| {
                                            inner.spawn((
                                                Text::new(format!("{}", h.level)),
                                                TextFont {
                                                    font_size: FontSize::Px(13.0),
                                                    ..default()
                                                },
                                                TextColor(Color::srgb(1.0, 0.88, 0.36)),
                                            ));
                                        });
                                    });

                                let xp_txt = if h.level >= 25 || xp.xp_for_next_level == 0 {
                                    "MAX LVL".to_string()
                                } else {
                                    format!("XP {}/{}", xp.xp_into_level, xp.xp_for_next_level)
                                };
                                lvl_col.spawn((
                                    Text::new(xp_txt),
                                    TextFont {
                                        font_size: FontSize::Px(9.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.85, 0.78, 0.45)),
                                ));
                            } else {
                                // برای دشمن: فقط سطح فعلی هیرو (بدون حلقه و مقدار XP)
                                let badge_d = sb.level_ring_size_px * 0.68;
                                lvl_col
                                    .spawn((
                                        Node {
                                            width: px(badge_d),
                                            height: px(badge_d),
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            border: UiRect::all(px(1.8)),
                                            border_radius: BorderRadius::MAX,
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.72, 0.76, 0.84, 0.85)),
                                        BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.94)),
                                    ))
                                    .with_children(|inner| {
                                        inner.spawn((
                                            Text::new(format!("{}", h.level)),
                                            TextFont {
                                                font_size: FontSize::Px(13.5),
                                                ..default()
                                            },
                                            TextColor(Color::srgb(0.92, 0.95, 1.0)),
                                        ));
                                    });
                            }
                        });

                        // ستون ۳: K / D / A با رنگ‌بندی مفهومی
                        row.spawn(Node {
                            width: px(86.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            column_gap: px(4.0),
                            ..default()
                        })
                        .with_children(|kda| {
                            kda.spawn((
                                Text::new(format!("{}", h.kills)),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.32, 0.96, 0.56)),
                            ));
                            kda.spawn((
                                Text::new("/"),
                                TextFont {
                                    font_size: FontSize::Px(11.5),
                                    ..default()
                                },
                                TextColor(Color::srgba(0.55, 0.62, 0.70, 0.80)),
                            ));
                            kda.spawn((
                                Text::new(format!("{}", h.deaths)),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.98, 0.36, 0.36)),
                            ));
                            kda.spawn((
                                Text::new("/"),
                                TextFont {
                                    font_size: FontSize::Px(11.5),
                                    ..default()
                                },
                                TextColor(Color::srgba(0.55, 0.62, 0.70, 0.80)),
                            ));
                            kda.spawn((
                                Text::new(format!("{}", h.assists)),
                                TextFont {
                                    font_size: FontSize::Px(12.5),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.45, 0.86, 1.0)),
                            ));
                        });

                        // ستون ۴ و ۵: گلد و آیتم‌ها (فقط برای هم‌تیمی‌ها — سرور برای دشمن None می‌فرستد)
                        if is_ally_team {
                            let gold_val = h.gold.unwrap_or(0);
                            row.spawn((
                                Node {
                                    width: px(74.0),
                                    padding: UiRect::axes(px(7.0), px(3.0)),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    column_gap: px(5.0),
                                    border_radius: BorderRadius::all(px(5.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.24, 0.19, 0.05, 0.82)),
                            ))
                            .with_children(|g| {
                                g.spawn((
                                    Node {
                                        width: px(9.5),
                                        height: px(9.5),
                                        border_radius: BorderRadius::MAX,
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(1.0, 0.82, 0.16)),
                                ));
                                g.spawn((
                                    Text::new(format!("{}", gold_val)),
                                    TextFont {
                                        font_size: FontSize::Px(12.0),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(1.0, 0.88, 0.35)),
                                ));
                            });

                            row.spawn(Node {
                                flex_grow: 1.0,
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: px(4.0),
                                ..default()
                            })
                            .with_children(|items_row| {
                                let inv_slice = h.inventory.as_deref().unwrap_or(&[]);
                                for slot_idx in 0..sb.max_item_slots {
                                    if let Some(inv_item) = inv_slice.iter().find(|it| it.slot == slot_idx) {
                                        if let Some(item_def) = items_cfg.get_item(&inv_item.item_id) {
                                            items_row
                                                .spawn(Node {
                                                    width: px(sb.item_icon_size_px),
                                                    height: px(sb.item_icon_size_px),
                                                    justify_content: JustifyContent::Center,
                                                    align_items: AlignItems::Center,
                                                    ..default()
                                                })
                                                .with_children(|slot_node| {
                                                    spawn_item_icon_badge(
                                                        slot_node,
                                                        asset_server,
                                                        icon_cache,
                                                        item_def,
                                                        sb.item_icon_size_px,
                                                        8.5,
                                                    );
                                                    if !item_def.modes.is_empty() {
                                                        let m_idx = inv_item.active_mode.min(item_def.modes.len() - 1);
                                                        let mc = item_def.modes[m_idx].color_rgb;
                                                        slot_node.spawn((
                                                            Node {
                                                                position_type: PositionType::Absolute,
                                                                right: px(2.0),
                                                                bottom: px(2.0),
                                                                width: px(6.0),
                                                                height: px(6.0),
                                                                border_radius: BorderRadius::MAX,
                                                                ..default()
                                                            },
                                                            BackgroundColor(Color::srgb(mc.0, mc.1, mc.2)),
                                                        ));
                                                    }
                                                });
                                            continue;
                                        }
                                    }
                                    items_row.spawn((
                                        Node {
                                            width: px(sb.item_icon_size_px),
                                            height: px(sb.item_icon_size_px),
                                            border: UiRect::all(px(1.0)),
                                            border_radius: BorderRadius::all(px(5.0)),
                                            ..default()
                                        },
                                        BorderColor::all(Color::srgba(0.24, 0.30, 0.38, 0.55)),
                                        BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.72)),
                                    ));
                                }
                            });
                        }
                    });
            }
        });
}

#[derive(SystemParam)]
struct ScoreboardUiParams<'w, 's> {
    config: Res<'w, GameConfig>,
    items_cfg: Res<'w, ItemsConfig>,
    asset_server: Res<'w, AssetServer>,
    icon_cache: ResMut<'w, ItemIconCache>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    match_flow: Res<'w, ClientMatchFlow>,
    chat_state: Res<'w, ChatUiState>,
    shop_ui: Res<'w, ShopUiState>,
    settings_ui: Res<'w, SettingsUiState>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    top_bar: Res<'w, LatestTopBarState>,
    scoreboard: Res<'w, LatestScoreboard>,
    cache: ResMut<'w, ScoreboardRenderCache>,
    root_q: Query<'w, 's, &'static mut Node, With<ScoreboardRoot>>,
    clock_q: Query<'w, 's, &'static mut Text, With<ScoreboardClockText>>,
    container_q: Query<'w, 's, (Entity, Option<&'static Children>), With<ScoreboardTablesContainer>>,
}

fn update_scoreboard_ui_system(
    mut commands: Commands,
    mut p: ScoreboardUiParams,
    mut last_clock_secs: Local<Option<u32>>,
) {
    let Ok(mut root_node) = p.root_q.single_mut() else {
        return;
    };

    let can_open = p.match_flow.is_in_game()
        && !p.chat_state.is_open
        && !p.shop_ui.search_focused
        && p.settings_ui.listening_slot.is_none()
        && !p.settings_ui.listening_vertical_aim;
    let is_open = can_open && p.keyboard.pressed(KeyCode::Backquote);

    if !is_open {
        if root_node.display != Display::None {
            root_node.display = Display::None;
        }
        p.cache.was_open = false;
        return;
    }

    if root_node.display != Display::Flex {
        root_node.display = Display::Flex;
    }

    let total_secs = p.top_bar.match_elapsed_secs.max(0.0) as u32;
    if *last_clock_secs != Some(total_secs) {
        *last_clock_secs = Some(total_secs);
        if let Ok(mut clock_txt) = p.clock_q.single_mut() {
            **clock_txt = format!("{:02}:{:02}", total_secs / 60, total_secs % 60);
        }
    }

    if p.cache.was_open && p.cache.last_snapshot == p.scoreboard.0 {
        return;
    }
    p.cache.was_open = true;
    p.cache.last_snapshot = p.scoreboard.0.clone();

    let my_team = p.hero_hud.0.team;
    let dawn_heroes: Vec<&ScoreboardHeroInfo> = p.scoreboard
        .0
        .iter()
        .filter(|h| h.team == TeamId::Dawn)
        .collect();
    let dusk_heroes: Vec<&ScoreboardHeroInfo> = p.scoreboard
        .0
        .iter()
        .filter(|h| h.team == TeamId::Dusk)
        .collect();

    if let Ok((cont_ent, ch_opt)) = p.container_q.single() {
        if let Some(ch) = ch_opt {
            for child in ch.iter() {
                safe_despawn(&mut commands, child);
            }
        }
        commands.entity(cont_ent).with_children(|parent| {
            spawn_scoreboard_team_table(
                parent,
                &p.config,
                &p.items_cfg,
                &p.asset_server,
                &mut p.icon_cache,
                TeamId::Dawn,
                my_team == TeamId::Dawn,
                &dawn_heroes,
            );
            spawn_scoreboard_team_table(
                parent,
                &p.config,
                &p.items_cfg,
                &p.asset_server,
                &mut p.icon_cache,
                TeamId::Dusk,
                my_team == TeamId::Dusk,
                &dusk_heroes,
            );
        });
    }
}


#[derive(SystemParam)]
struct AudioSyncStateParams<'w> {
    config: Res<'w, GameConfig>,
    pause_state: Res<'w, LatestPauseState>,
    match_flow: Res<'w, ClientMatchFlow>,
    render_state: Res<'w, ClientRenderState>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    match_result: Res<'w, LatestMatchResult>,
    latest_creeps: Res<'w, LatestCreeps>,
    latest_couriers: Res<'w, LatestCouriers>,
    latest_turrets: Res<'w, LatestTurrets>,
    latest_barracks: Res<'w, LatestBarracks>,
    latest_ancients: Res<'w, LatestAncients>,
    camera_control: Res<'w, CameraControlState>,
    top_bar: Res<'w, LatestTopBarState>,
    weather_vfx: ResMut<'w, WeatherVfxState>,
    audio_ctx: ResMut<'w, AudioFrameContext>,
    audio_q: ResMut<'w, AudioEventQueue>,
}

#[derive(Default)]
struct AudioTransitionTracker {
    prev_in_game: bool,
    match_start_played: bool,
    prev_match_elapsed_secs: f32,
    prev_pause_phase: Option<PausePhase>,
    prev_unpause_countdown_sec: Option<u32>,
    prev_dead: bool,
    prev_courier_dead: bool,
    prev_weapon: Option<ActiveWeaponSlot>,
    prev_upper: Option<UpperBodyAction>,
    prev_traversal: bool,
    prev_traversal_anim: String,
    prev_winner: Option<TeamId>,
    prev_dead_turrets: Vec<bool>,
    prev_dead_barracks: Vec<bool>,
    prev_dead_ancients: Vec<bool>,
}

fn sync_audio_context_system(
    mut p: AudioSyncStateParams,
    mut tr: Local<AudioTransitionTracker>,
) {
    let in_game = p.match_flow.is_in_game();
    p.audio_ctx.in_game = in_game;
    p.audio_ctx.match_elapsed_secs = p.top_bar.match_elapsed_secs;
    p.audio_ctx.hero_pos = p.render_state.soldier_pos;
    p.audio_ctx.listener_pos = p
        .camera_control
        .free_look_target
        .unwrap_or(p.render_state.soldier_pos + p.camera_control.current_cursor_lead);
    p.audio_ctx.hero_hp_ratio = (p.hero_hud.0.hp / p.hero_hud.0.max_hp.max(1.0)).clamp(0.0, 1.0);
    p.audio_ctx.hero_is_dead = p.render_state.is_dead;
    p.audio_ctx.current_locomotion = p.render_state.current_locomotion.clone();
    p.audio_ctx.traversal_active = p.render_state.traversal_active;
    p.audio_ctx.swing_in_air = p.render_state.traversal_active
        && p.render_state.swing_pulley_pos.is_some()
        && p.render_state.swing_throw_progress >= 0.99
        && p.render_state.traversal_anim_name == "start_swing";
    p.audio_ctx.in_water = p.render_state.in_water;
    p.audio_ctx.current_weather = p.top_bar.current_weather;
    p.weather_vfx.active_weather = if in_game { p.top_bar.current_weather } else { None };
    p.weather_vfx.camera_focus = p.audio_ctx.listener_pos;

    // نزدیک‌ترین Courier در حال پرواز و نزدیک‌ترین سرباز لاین در حال دویدن
    let listener = p.audio_ctx.listener_pos;
    p.audio_ctx.active_courier_pos = p
        .latest_couriers
        .0
        .iter()
        .filter(|c| !c.is_dead && c.is_visible && c.order != CourierOrder::Idle)
        .min_by(|a, b| {
            a.pos
                .distance_squared(listener)
                .total_cmp(&b.pos.distance_squared(listener))
        })
        .map(|c| c.pos);

    let mut nearest_creep: Option<(f32, Vec3)> = None;
    let mut running_count = 0usize;
    for c in &p.latest_creeps.0 {
        if !c.is_dead && c.is_visible && c.anim_state == CreepAnimState::Run {
            running_count += 1;
            let d2 = c.pos.distance_squared(listener);
            if nearest_creep.map_or(true, |(bd2, _)| d2 < bd2) {
                nearest_creep = Some((d2, c.pos));
            }
        }
    }
    p.audio_ctx.running_creeps_nearest_pos = nearest_creep.map(|(_, pos)| pos);
    p.audio_ctx.running_creeps_count = running_count;

    p.audio_ctx.active_beams.clear();
    p.audio_ctx.active_grenade_zones.clear();
    if in_game && !p.render_state.is_dead {
        p.audio_ctx.sonic_debuff_remaining = p.hero_hud.0.sonic_debuff_remaining;
        p.audio_ctx.sonic_debuff_total = p.hero_hud.0.sonic_debuff_total;
    } else {
        p.audio_ctx.sonic_debuff_remaining = 0.0;
        p.audio_ctx.sonic_debuff_total = 0.0;
    }
    if in_game {
        for b in &p.render_state.electric_beams {
            p.audio_ctx.active_beams.push(ActiveBeamAudio {
                id: b.id,
                hero_id: b.hero_id.clone(),
                start_pos: b.start_pos,
                end_pos: b.end_pos,
                hit_any: b.hit_any,
            });
        }
        for z in &p.render_state.grenade_zones {
            p.audio_ctx.active_grenade_zones.push((z.id, z.kind, z.pos, z.radius));
        }
    }

    if !in_game {
        tr.prev_in_game = false;
        return;
    }

    if !tr.prev_in_game {
        tr.prev_in_game = true;
    }
    let first_wave_t = p.config.creeps.first_wave_delay_secs;
    let cur_elapsed = p.top_bar.match_elapsed_secs;
    if !tr.match_start_played && cur_elapsed >= first_wave_t {
        tr.match_start_played = true;
        if tr.prev_match_elapsed_secs < first_wave_t || cur_elapsed < first_wave_t + 3.0 {
            p.audio_q.0.push(ClientAudioEvent::MatchStarted);
        }
    }
    tr.prev_match_elapsed_secs = cur_elapsed;

    let cur_pause = p.pause_state.0.phase;
    if tr.prev_pause_phase != Some(cur_pause) {
        if cur_pause == PausePhase::Paused && tr.prev_pause_phase.is_some() {
            p.audio_q.0.push(ClientAudioEvent::GamePaused);
        }
        if cur_pause != PausePhase::UnpauseCountdown {
            tr.prev_unpause_countdown_sec = None;
        }
        tr.prev_pause_phase = Some(cur_pause);
    }
    if cur_pause == PausePhase::UnpauseCountdown {
        let sec = p.pause_state.0.countdown_remaining_secs.ceil().max(1.0) as u32;
        if tr.prev_unpause_countdown_sec != Some(sec) {
            tr.prev_unpause_countdown_sec = Some(sec);
            p.audio_q.0.push(ClientAudioEvent::UnpauseCountdownTick);
        }
    }

    if p.render_state.is_dead && !tr.prev_dead {
        p.audio_q.0.push(ClientAudioEvent::HeroDeath);
    } else if !p.render_state.is_dead && tr.prev_dead {
        p.audio_q.0.push(ClientAudioEvent::HeroRespawn);
    }
    tr.prev_dead = p.render_state.is_dead;

    if p.hero_hud.0.courier_is_dead && !tr.prev_courier_dead {
        p.audio_q.0.push(ClientAudioEvent::CourierDeath);
    } else if !p.hero_hud.0.courier_is_dead && tr.prev_courier_dead {
        p.audio_q.0.push(ClientAudioEvent::CourierRespawn);
    }
    tr.prev_courier_dead = p.hero_hud.0.courier_is_dead;

    if let Some(prev_w) = tr.prev_weapon {
        if prev_w != p.hero_hud.0.active_weapon {
            p.audio_q.0.push(ClientAudioEvent::WeaponSwitch);
        }
    }
    tr.prev_weapon = Some(p.hero_hud.0.active_weapon);

    if tr.prev_upper != Some(p.render_state.upper_action) {
        match p.render_state.upper_action {
            UpperBodyAction::Reloading => {
                p.audio_q.0.push(if p.hero_hud.0.active_weapon == ActiveWeaponSlot::Pistol {
                    ClientAudioEvent::PistolReload
                } else {
                    ClientAudioEvent::PrimaryReload
                });
            }
            UpperBodyAction::TossGrenade => {
                p.audio_q.0.push(ClientAudioEvent::GrenadeThrow);
            }
            _ => {}
        }
        tr.prev_upper = Some(p.render_state.upper_action);
    }

    if p.render_state.traversal_active {
        let cur_anim = &p.render_state.traversal_anim_name;
        if !tr.prev_traversal || tr.prev_traversal_anim != *cur_anim {
            if cur_anim == "start_swing" {
                p.audio_q.0.push(ClientAudioEvent::SwingStart);
            } else if cur_anim == "end_swing" {
                p.audio_q.0.push(ClientAudioEvent::SwingEnd);
            } else if !tr.prev_traversal {
                p.audio_q.0.push(ClientAudioEvent::TraversalMove {
                    anim_name: cur_anim.clone(),
                });
            }
        }
        tr.prev_traversal_anim = cur_anim.clone();
    } else if tr.prev_traversal {
        if tr.prev_traversal_anim == "end_swing" {
            p.audio_q.0.push(ClientAudioEvent::SwingLand);
        }
        tr.prev_traversal_anim.clear();
    }
    tr.prev_traversal = p.render_state.traversal_active;

    if tr.prev_winner.is_none() {
        if let Some(winner) = p.match_result.0 {
            p.audio_q.0.push(ClientAudioEvent::MatchEnded {
                victory: winner == p.hero_hud.0.team,
            });
            tr.prev_winner = Some(winner);
        }
    }

    if tr.prev_dead_turrets.len() != p.latest_turrets.0.len() {
        tr.prev_dead_turrets = p.latest_turrets.0.iter().map(|t| t.is_dead).collect();
    } else {
        for (i, t) in p.latest_turrets.0.iter().enumerate() {
            if t.is_dead && !tr.prev_dead_turrets[i] {
                p.audio_q.0.push(ClientAudioEvent::TurretDestroyed {
                    pos: p.config.map.turrets[i].model_transform.location_vec(),
                });
            }
            tr.prev_dead_turrets[i] = t.is_dead;
        }
    }

    if tr.prev_dead_barracks.len() != p.latest_barracks.0.len() {
        tr.prev_dead_barracks = p.latest_barracks.0.iter().map(|b| b.is_dead).collect();
    } else {
        for (i, b) in p.latest_barracks.0.iter().enumerate() {
            if b.is_dead && !tr.prev_dead_barracks[i] {
                p.audio_q.0.push(ClientAudioEvent::BuildingDestroyed {
                    pos: p.config.map.barracks[i].model_transform.location_vec(),
                });
            }
            tr.prev_dead_barracks[i] = b.is_dead;
        }
    }

    if tr.prev_dead_ancients.len() != p.latest_ancients.0.len() {
        tr.prev_dead_ancients = p.latest_ancients.0.iter().map(|a| a.is_dead).collect();
    } else {
        for (i, a) in p.latest_ancients.0.iter().enumerate() {
            if a.is_dead && !tr.prev_dead_ancients[i] {
                p.audio_q.0.push(ClientAudioEvent::BuildingDestroyed {
                    pos: p.config.map.ancients[i].model_transform.location_vec(),
                });
            }
            tr.prev_dead_ancients[i] = a.is_dead;
        }
    }
}

// =============================================================================
// سیستم پیش‌نمایش، ورودی مینی‌مپ و افکت‌های سه‌بعدی تلپورت (پورتال + استوانه + ایلوژن آبی شفاف)
// =============================================================================

#[derive(Component)]
struct TeleportPreviewRingMarker {
    mat_handle: Handle<TeleportPortalMaterial>,
}

#[derive(Component)]
struct MinimapTeleportPreviewDot;

#[derive(Component)]
struct TeleportPortalVisual {
    slot_index: usize,
    is_dest: bool,
    is_cylinder: bool,
    mat_handle: Handle<TeleportPortalMaterial>,
}

#[derive(Component)]
struct TeleportIllusionVisual {
    slot_index: usize,
    model_path: String,
    styled: bool,
    animated: bool,
}

#[derive(Component)]
struct TeleportIllusionStyled;

#[derive(SystemParam)]
struct TeleportPreviewParams<'w, 's> {
    config: Res<'w, GameConfig>,
    items_cfg: Res<'w, ItemsConfig>,
    match_flow: Res<'w, ClientMatchFlow>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    render_state: Res<'w, ClientRenderState>,
    latest_turrets: Res<'w, LatestTurrets>,
    latest_barracks: Res<'w, LatestBarracks>,
    latest_ancients: Res<'w, LatestAncients>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    mouse_button: Res<'w, ButtonInput<MouseButton>>,
    window_q: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera_q: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MobaCamera>>,
    minimap_root_q: Query<'w, 's, Entity, With<MinimapRoot>>,
    preview_ring_q: Query<'w, 's, (Entity, &'static TeleportPreviewRingMarker, &'static mut Transform), Without<MinimapTeleportPreviewDot>>,
    minimap_dot_q: Query<'w, 's, (Entity, &'static mut Node, &'static mut BackgroundColor), With<MinimapTeleportPreviewDot>>,
}

fn teleport_preview_and_input_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut portal_mats: ResMut<Assets<TeleportPortalMaterial>>,
    mut teleport_preview: ResMut<TeleportPreviewState>,
    mut outgoing: ResMut<ShopOutgoingQueue>,
    mut p: TeleportPreviewParams,
) {
    if !teleport_preview.active {
        for (ent, _, _) in &p.preview_ring_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _) in &p.minimap_dot_q {
            safe_despawn(&mut commands, ent);
        }
        teleport_preview.valid_dest = None;
        teleport_preview.cursor_world_pos = None;
        return;
    }

    if !p.match_flow.is_in_game()
        || p.render_state.is_dead
        || p.hero_hud.0.is_teleporting
        || p.hero_hud.0.teleport_cooldown_remaining > 0.0
        || p.hero_hud.0.tp_slot.as_ref().map_or(true, |it| it.count == 0)
    {
        teleport_preview.active = false;
        return;
    }

    if p.keyboard.just_pressed(KeyCode::Escape) || p.mouse_button.just_pressed(MouseButton::Right) {
        teleport_preview.active = false;
        return;
    }

    let Ok(window) = p.window_q.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };

    let min_x = window.width() - MINIMAP_MARGIN_PX - MINIMAP_WIDTH_PX;
    let max_x = window.width() - MINIMAP_MARGIN_PX;
    let min_y = window.height() - MINIMAP_MARGIN_PX - MINIMAP_HEIGHT_PX;
    let max_y = window.height() - MINIMAP_MARGIN_PX;

    let inside_minimap =
        cursor.x >= min_x && cursor.x <= max_x && cursor.y >= min_y && cursor.y <= max_y;

    let mut requested_pos_opt: Option<Vec3> = None;
    if inside_minimap {
        let u = ((cursor.x - min_x) / MINIMAP_WIDTH_PX).clamp(0.0, 1.0);
        let v = ((cursor.y - min_y) / MINIMAP_HEIGHT_PX).clamp(0.0, 1.0);
        let world_x = (u - 0.5) * p.config.map.map_dimensions.0;
        let world_z = (v - 0.5) * p.config.map.map_dimensions.1;
        requested_pos_opt = Some(Vec3::new(world_x, 0.0, world_z));
    } else if let Ok((cam, cam_tf)) = p.camera_q.single() {
        if let Ok(ray) = cam.viewport_to_world(cam_tf, cursor) {
            let plane_y = p.render_state.soldier_pos.y;
            if ray.direction.y.abs() > 1e-4 {
                let t = (plane_y - ray.origin.y) / ray.direction.y;
                if t > 0.0 {
                    requested_pos_opt = Some(ray.origin + *ray.direction * t);
                }
            }
        }
    }

    let Some(requested_pos) = requested_pos_opt else {
        return;
    };

    let valid_dest = resolve_teleport_destination_from_snapshots(
        &p.config,
        &p.items_cfg,
        &p.latest_turrets.0,
        &p.latest_barracks.0,
        &p.latest_ancients.0,
        p.hero_hud.0.team,
        requested_pos,
        inside_minimap,
    );

    teleport_preview.valid_dest = valid_dest;
    teleport_preview.cursor_world_pos = Some(requested_pos);
    teleport_preview.from_minimap = inside_minimap;

    let mut display_pos = valid_dest.unwrap_or(requested_pos);
    if valid_dest.is_none() {
        display_pos.y = moba_shared::sample_camera_focus_y(&p.config, display_pos.x, display_pos.z);
    }

    let tp_cfg = &p.items_cfg.teleport;
    let (ring_col, mode_val) = if valid_dest.is_some() {
        (
            Vec4::new(
                tp_cfg.preview_valid_color_rgb.0,
                tp_cfg.preview_valid_color_rgb.1,
                tp_cfg.preview_valid_color_rgb.2,
                1.0,
            ),
            1.0_f32,
        )
    } else {
        (
            Vec4::new(
                tp_cfg.preview_invalid_color_rgb.0,
                tp_cfg.preview_invalid_color_rgb.1,
                tp_cfg.preview_invalid_color_rgb.2,
                1.0,
            ),
            2.0_f32,
        )
    };

    let world_ring_pos = display_pos + Vec3::Y * 0.45;
    let ring_size = tp_cfg.portal_radius * 2.2;
    if let Some((_, marker, mut tf)) = p.preview_ring_q.iter_mut().next() {
        tf.translation = world_ring_pos;
        if let Some(mut mat) = portal_mats.get_mut(&marker.mat_handle) {
            mat.uniforms.core_color = ring_col;
            mat.uniforms.edge_color = ring_col;
            mat.uniforms.params.y = tp_cfg.portal_bloom_intensity;
            mat.uniforms.params.w = mode_val;
        }
    } else {
        let mesh = meshes.add(Plane3d::default().mesh().size(ring_size, ring_size));
        let mat_handle = portal_mats.add(TeleportPortalMaterial {
            uniforms: TeleportPortalUniforms {
                core_color: ring_col,
                edge_color: ring_col,
                params: Vec4::new(0.0, tp_cfg.portal_bloom_intensity, 0.0, mode_val),
            },
        });
        commands.spawn((
            TeleportPreviewRingMarker {
                mat_handle: mat_handle.clone(),
            },
            Mesh3d(mesh),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(world_ring_pos),
            NotShadowCaster,
        ));
    }

    // نشانگر پیش‌نمایش روی مینی‌مپ
    if let Ok(mm_root) = p.minimap_root_q.single() {
        let uv = world_to_minimap_uv(&p.config, display_pos.x, display_pos.z);
        let dot_color = if valid_dest.is_some() {
            Color::srgb(
                tp_cfg.preview_valid_color_rgb.0,
                tp_cfg.preview_valid_color_rgb.1,
                tp_cfg.preview_valid_color_rgb.2,
            )
        } else {
            Color::srgb(
                tp_cfg.preview_invalid_color_rgb.0,
                tp_cfg.preview_invalid_color_rgb.1,
                tp_cfg.preview_invalid_color_rgb.2,
            )
        };
        if let Some((_, mut node, mut bg)) = p.minimap_dot_q.iter_mut().next() {
            node.left = px((uv.x * MINIMAP_WIDTH_PX - 6.0).clamp(0.0, MINIMAP_WIDTH_PX - 12.0));
            node.top = px((uv.y * MINIMAP_HEIGHT_PX - 6.0).clamp(0.0, MINIMAP_HEIGHT_PX - 12.0));
            *bg = dot_color.into();
        } else {
            commands.entity(mm_root).with_children(|mm| {
                mm.spawn((
                    MinimapTeleportPreviewDot,
                    Pickable::IGNORE,
                    Node {
                        position_type: PositionType::Absolute,
                        left: px((uv.x * MINIMAP_WIDTH_PX - 6.0).clamp(0.0, MINIMAP_WIDTH_PX - 12.0)),
                        top: px((uv.y * MINIMAP_HEIGHT_PX - 6.0).clamp(0.0, MINIMAP_HEIGHT_PX - 12.0)),
                        width: px(12.0),
                        height: px(12.0),
                        border: UiRect::all(px(1.5)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BorderColor::all(Color::WHITE),
                    BackgroundColor(dot_color),
                ));
            });
        }
    }

    if p.mouse_button.just_pressed(MouseButton::Left) && !teleport_preview.wait_left_release_after_confirm {
        if let Some(dest) = valid_dest {
            outgoing.0.push(ClientLobbyMessage::StartTeleport {
                inv_index: 0,
                target_pos: dest,
                from_minimap: inside_minimap,
            });
            teleport_preview.active = false;
            teleport_preview.wait_left_release_after_confirm = true;
            teleport_preview.suppress_fire_this_frame = true;
        }
    }
}

#[derive(SystemParam)]
struct TeleportVisualParams<'w, 's> {
    items_cfg: Res<'w, ItemsConfig>,
    match_flow: Res<'w, ClientMatchFlow>,
    latest_teleports: Res<'w, LatestActiveTeleports>,
    asset_server: Res<'w, AssetServer>,
    gltf_assets: Res<'w, Assets<Gltf>>,
    clip_assets: Res<'w, Assets<AnimationClip>>,
    mut_meshes: ResMut<'w, Assets<Mesh>>,
    portal_mats: ResMut<'w, Assets<TeleportPortalMaterial>>,
    std_mats: ResMut<'w, Assets<StandardMaterial>>,
    animation_graphs: ResMut<'w, Assets<AnimationGraph>>,
    hero_anim_cache: ResMut<'w, HeroModelAnimCache>,
    portal_q: Query<'w, 's, (Entity, &'static TeleportPortalVisual, &'static mut Transform), Without<TeleportIllusionVisual>>,
    illusion_q: Query<'w, 's, (Entity, &'static mut TeleportIllusionVisual, &'static mut Transform), Without<TeleportPortalVisual>>,
    children_q: Query<'w, 's, &'static Children>,
    mesh_mat_q: Query<'w, 's, Entity, (With<MeshMaterial3d<StandardMaterial>>, Without<TeleportIllusionStyled>)>,
    anim_player_q: Query<'w, 's, (Option<&'static AnimationGraphHandle>, &'static mut AnimationPlayer, &'static mut AnimationTransitions)>,
}

#[derive(Component)]
struct SimorghFeatherDropVisual {
    drop_id: u64,
    base_pos: Vec3,
}

#[derive(Component)]
struct SimorghFeatherBody;

#[derive(Component)]
struct SimorghFeatherGroundRing {
    spin_mult: f32,
}

#[derive(Component)]
struct SimorghFeatherEmber {
    index: usize,
    total: usize,
}

#[derive(Component)]
struct SimorghReincarnationBeaconVisual {
    slot_index: usize,
    elapsed_secs: f32,
    total_secs: f32,
    feather_mat: Handle<vfx_client::SimorghReincarnationMaterial>,
    aura_mat: Handle<vfx_client::SimorghReincarnationMaterial>,
    powder_mat: Handle<vfx_client::SimorghReincarnationMaterial>,
}

#[derive(Component)]
struct SimorghReincFeatherBody {
    slot_index: usize,
}

#[derive(Component)]
struct SimorghReincPowderParticle {
    slot_index: usize,
    index: usize,
    total: usize,
    dir: Vec3,
    speed: f32,
}

#[derive(Component)]
struct SimorghReincLight {
    slot_index: usize,
}

#[derive(SystemParam)]
struct SimorghVisualRes<'w> {
    time: Res<'w, Time>,
    match_flow: Res<'w, ClientMatchFlow>,
    items_cfg: Res<'w, ItemsConfig>,
    render_state: ResMut<'w, ClientRenderState>,
    pending_simorgh: ResMut<'w, PendingSimorghPickup>,
    remotes: Res<'w, LatestRemotePlayers>,
    outgoing: ResMut<'w, ShopOutgoingQueue>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    reinc_mats: ResMut<'w, Assets<vfx_client::SimorghReincarnationMaterial>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_simorgh_feather_visuals_system(
    mut commands: Commands,
    mut r: SimorghVisualRes,
    mut drop_q: Query<
        (Entity, &SimorghFeatherDropVisual, &mut Transform, &mut Visibility),
        (
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincFeatherBody>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut body_q: Query<
        &mut Transform,
        (
            With<SimorghFeatherBody>,
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincFeatherBody>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut ring_q: Query<
        (&SimorghFeatherGroundRing, &mut Transform),
        (
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincFeatherBody>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut ember_q: Query<
        (&SimorghFeatherEmber, &mut Transform),
        (
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincFeatherBody>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut beacon_q: Query<
        (Entity, &mut SimorghReincarnationBeaconVisual, &mut Transform),
        (
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincFeatherBody>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut reinc_feather_q: Query<
        (&SimorghReincFeatherBody, &mut Transform),
        (
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincPowderParticle>,
        ),
    >,
    mut reinc_powder_q: Query<
        (&SimorghReincPowderParticle, &mut Transform),
        (
            Without<SimorghFeatherDropVisual>,
            Without<SimorghFeatherBody>,
            Without<SimorghFeatherGroundRing>,
            Without<SimorghFeatherEmber>,
            Without<SimorghReincarnationBeaconVisual>,
            Without<SimorghReincFeatherBody>,
        ),
    >,
    mut reinc_light_q: Query<(&SimorghReincLight, &mut PointLight)>,
) {
    let time = &r.time;
    let match_flow = &r.match_flow;
    let items_cfg = &r.items_cfg;
    let render_state = &mut r.render_state;
    let pending_simorgh = &mut r.pending_simorgh;
    let remotes = &r.remotes;
    let outgoing = &mut r.outgoing;
    let meshes = &mut r.meshes;
    let materials = &mut r.materials;
    let reinc_mats = &mut r.reinc_mats;
    if !match_flow.is_in_game() {
        render_state.simorgh_feather_drop = None;
        pending_simorgh.0 = None;
        for (ent, _, _, _) in &drop_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _) in &beacon_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let t = time.elapsed_secs();
    let sf = &items_cfg.simorgh_feather;

    // ۱. برداشتن خودکار هنگام رسیدن هیرو به شعاع پر سیمرغ پس از کلیک راست از راه دور
    if let Some(pending_id) = pending_simorgh.0 {
        if let Some(ref drop) = render_state.simorgh_feather_drop {
            if drop.id != pending_id || render_state.is_dead {
                pending_simorgh.0 = None;
            } else {
                let d_xz = Vec2::new(
                    render_state.soldier_pos.x - drop.pos.x,
                    render_state.soldier_pos.z - drop.pos.z,
                )
                .length();
                if d_xz <= sf.pickup_radius {
                    outgoing.0.push(ClientLobbyMessage::PickupSimorghFeather { drop_id: drop.id });
                    pending_simorgh.0 = None;
                }
            }
        } else {
            pending_simorgh.0 = None;
        }
    }

    // ۲. رندر سه‌بعدی پر سیمرغ با جزئیات واقعی (ساقه، ریشه‌های لایه‌ای طلایی-آتشین، چشمک فیروزه‌ای، ستون نور و اخگرهای شناور)
    if let Some(ref drop) = render_state.simorgh_feather_drop {
        let mut found = false;
        let bob = (t * sf.drop_bob_speed).sin() * sf.drop_bob_amplitude;
        for (ent, vis_c, mut tf, mut vis) in &mut drop_q {
            if vis_c.drop_id == drop.id {
                found = true;
                tf.translation = vis_c.base_pos;
                *vis = if drop.is_visible { Visibility::Visible } else { Visibility::Hidden };
            } else {
                safe_despawn(&mut commands, ent);
            }
        }
        if found {
            for mut body_tf in &mut body_q {
                body_tf.translation = Vec3::Y * (sf.drop_hover_height + bob);
                body_tf.rotation =
                    Quat::from_rotation_y(t * sf.drop_spin_speed) * Quat::from_rotation_z(0.24);
            }
            for (ring, mut ring_tf) in &mut ring_q {
                ring_tf.rotation = Quat::from_rotation_y(t * sf.drop_spin_speed * ring.spin_mult);
                let pulse = 1.0 + (t * sf.drop_bob_speed * 1.4).sin() * 0.04;
                ring_tf.scale = Vec3::new(pulse, 1.0, pulse);
            }
            for (ember, mut ember_tf) in &mut ember_q {
                let total = ember.total.max(1) as f32;
                let phase = (ember.index as f32 / total) * std::f32::consts::TAU;
                let angle = t * sf.drop_ember_orbit_speed + phase;
                let rise = ((t * 0.55 + ember.index as f32 / total) % 1.0) * sf.drop_beam_height * 0.72;
                let r = sf.drop_ember_orbit_radius * (1.0 - rise / (sf.drop_beam_height * 1.15)).max(0.25);
                ember_tf.translation = Vec3::new(angle.cos() * r, 0.25 + rise, angle.sin() * r);
                let s = (1.0 - (rise / (sf.drop_beam_height * 0.72)).powi(2)).clamp(0.25, 1.0);
                ember_tf.scale = Vec3::splat(s);
            }
        }
        if !found {
            let core_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(sf.drop_core_color_rgb.0, sf.drop_core_color_rgb.1, sf.drop_core_color_rgb.2),
                emissive: LinearRgba::new(sf.drop_emissive_rgb.0, sf.drop_emissive_rgb.1, sf.drop_emissive_rgb.2, 1.0),
                metallic: 0.70,
                perceptual_roughness: 0.20,
                ..default()
            });
            let tip_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(sf.drop_tip_color_rgb.0, sf.drop_tip_color_rgb.1, sf.drop_tip_color_rgb.2),
                emissive: LinearRgba::new(sf.drop_tip_emissive_rgb.0, sf.drop_tip_emissive_rgb.1, sf.drop_tip_emissive_rgb.2, 1.0),
                metallic: 0.55,
                perceptual_roughness: 0.22,
                ..default()
            });
            let eye_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(sf.drop_eye_color_rgb.0, sf.drop_eye_color_rgb.1, sf.drop_eye_color_rgb.2),
                emissive: LinearRgba::new(sf.drop_eye_emissive_rgb.0, sf.drop_eye_emissive_rgb.1, sf.drop_eye_emissive_rgb.2, 1.0),
                unlit: true,
                ..default()
            });
            let quill_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(sf.drop_quill_color_rgb.0, sf.drop_quill_color_rgb.1, sf.drop_quill_color_rgb.2),
                emissive: LinearRgba::new(
                    sf.drop_emissive_rgb.0 * 0.45,
                    sf.drop_emissive_rgb.1 * 0.45,
                    sf.drop_emissive_rgb.2 * 0.45,
                    1.0,
                ),
                metallic: 0.35,
                perceptual_roughness: 0.25,
                ..default()
            });
            let outer_ring_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(sf.drop_core_color_rgb.0, sf.drop_core_color_rgb.1, sf.drop_core_color_rgb.2, 0.85),
                emissive: LinearRgba::new(sf.drop_emissive_rgb.0 * 0.85, sf.drop_emissive_rgb.1 * 0.85, sf.drop_emissive_rgb.2 * 0.85, 1.0),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let inner_ring_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(sf.drop_tip_color_rgb.0, sf.drop_tip_color_rgb.1, sf.drop_tip_color_rgb.2, 0.80),
                emissive: LinearRgba::new(sf.drop_tip_emissive_rgb.0 * 0.75, sf.drop_tip_emissive_rgb.1 * 0.75, sf.drop_tip_emissive_rgb.2 * 0.75, 1.0),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let beam_mat = materials.add(StandardMaterial {
                base_color: Color::srgba(
                    sf.drop_core_color_rgb.0,
                    sf.drop_core_color_rgb.1,
                    sf.drop_core_color_rgb.2,
                    sf.drop_beam_alpha,
                ),
                emissive: LinearRgba::new(
                    sf.drop_emissive_rgb.0 * 0.40,
                    sf.drop_emissive_rgb.1 * 0.40,
                    sf.drop_emissive_rgb.2 * 0.40,
                    1.0,
                ),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            });
            let ember_mat = materials.add(StandardMaterial {
                base_color: Color::srgb(sf.drop_core_color_rgb.0, sf.drop_core_color_rgb.1, sf.drop_core_color_rgb.2),
                emissive: LinearRgba::new(sf.drop_emissive_rgb.0 * 1.15, sf.drop_emissive_rgb.1 * 1.15, sf.drop_emissive_rgb.2 * 1.15, 1.0),
                unlit: true,
                ..default()
            });

            let quill_mesh = meshes.add(Cylinder::new(0.022, 1.24));
            let vane_mesh = meshes.add(Capsule3d::new(0.045, 0.30));
            let crown_mesh = meshes.add(Capsule3d::new(0.075, 0.24));
            let eye_halo_mesh = meshes.add(Sphere::new(0.115));
            let eye_core_mesh = meshes.add(Sphere::new(0.072));
            let outer_r = (sf.pickup_radius * 0.56).max(0.55);
            let outer_ring_mesh = meshes.add(Torus::new((outer_r - 0.06).max(0.08), outer_r));
            let inner_r = (sf.pickup_radius * 0.34).max(0.32);
            let inner_ring_mesh = meshes.add(Torus::new((inner_r - 0.045).max(0.06), inner_r));
            let beam_mesh = meshes.add(Cylinder::new(sf.drop_beam_radius, sf.drop_beam_height));
            let ember_mesh = meshes.add(Sphere::new(0.045));

            commands
                .spawn((
                    SimorghFeatherDropVisual {
                        drop_id: drop.id,
                        base_pos: drop.pos,
                    },
                    Transform::from_translation(drop.pos),
                    if drop.is_visible { Visibility::Visible } else { Visibility::Hidden },
                ))
                .with_children(|root| {
                    // بدنه پر سیمرغ (شناور و چرخان)
                    root.spawn((
                        SimorghFeatherBody,
                        Transform::from_translation(Vec3::Y * sf.drop_hover_height)
                            .with_scale(Vec3::splat(sf.drop_visual_scale)),
                        Visibility::Inherited,
                    ))
                    .with_children(|feather| {
                        // ساقه مرکزی پر (Rachis)
                        feather.spawn((
                            Mesh3d(quill_mesh),
                            MeshMaterial3d(quill_mat),
                            Transform::from_xyz(0.0, -0.04, 0.0),
                            NotShadowCaster,
                        ));

                        // ۷ جفت ریشه و پرک متقارن در دو طرف ساقه (از طلایی در پایه تا آتشین در نوک)
                        let barb_rows: [(f32, f32, f32, bool); 7] = [
                            (-0.34, 0.44, 0.76, false),
                            (-0.20, 0.68, 0.72, false),
                            (-0.05, 0.92, 0.68, false),
                            (0.11, 1.05, 0.64, false),
                            (0.26, 0.98, 0.60, true),
                            (0.40, 0.76, 0.54, true),
                            (0.51, 0.48, 0.46, true),
                        ];
                        for (y_off, len_scale, angle_rad, is_tip) in barb_rows {
                            let mat = if is_tip { tip_mat.clone() } else { core_mat.clone() };
                            for side in [-1.0_f32, 1.0_f32] {
                                let x_off = side * (0.14 * len_scale + 0.03);
                                feather.spawn((
                                    Mesh3d(vane_mesh.clone()),
                                    MeshMaterial3d(mat.clone()),
                                    Transform::from_xyz(x_off, y_off, 0.0)
                                        .with_rotation(Quat::from_rotation_z(-side * angle_rad))
                                        .with_scale(Vec3::new(0.85, len_scale, 0.24)),
                                    NotShadowCaster,
                                ));
                            }
                        }

                        // نوک کشیده و آتشین بالای پر
                        feather.spawn((
                            Mesh3d(crown_mesh),
                            MeshMaterial3d(tip_mat.clone()),
                            Transform::from_xyz(0.0, 0.60, 0.0)
                                .with_scale(Vec3::new(0.95, 1.05, 0.25)),
                            NotShadowCaster,
                        ));

                        // چشمک فیروزه‌ای اسطوره‌ای پر سیمرغ (قابل مشاهده از هر دو سمت)
                        feather.spawn((
                            Mesh3d(eye_halo_mesh),
                            MeshMaterial3d(core_mat.clone()),
                            Transform::from_xyz(0.0, 0.28, 0.0)
                                .with_scale(Vec3::new(1.05, 1.45, 0.32)),
                            NotShadowCaster,
                        ));
                        feather.spawn((
                            Mesh3d(eye_core_mesh),
                            MeshMaterial3d(eye_mat),
                            Transform::from_xyz(0.0, 0.28, 0.0)
                                .with_scale(Vec3::new(0.95, 1.35, 0.55)),
                            NotShadowCaster,
                        ));

                        // نور طلایی گرم خود پر سیمرغ
                        feather.spawn((
                            PointLight {
                                color: Color::srgb(sf.drop_core_color_rgb.0, sf.drop_core_color_rgb.1, sf.drop_core_color_rgb.2),
                                intensity: sf.drop_light_intensity,
                                range: sf.drop_light_range,
                                shadow_maps_enabled: false,
                                ..default()
                            },
                            Transform::from_translation(Vec3::Y * 0.25),
                        ));
                    });

                    // دو حلقه جادویی هم‌مرکز و چرخان روی زمین (نشان‌دهنده آیتم قابل برداشت)
                    root.spawn((
                        SimorghFeatherGroundRing { spin_mult: 0.7 },
                        Mesh3d(outer_ring_mesh),
                        MeshMaterial3d(outer_ring_mat),
                        Transform::from_xyz(0.0, 0.08, 0.0),
                        NotShadowCaster,
                    ));
                    root.spawn((
                        SimorghFeatherGroundRing { spin_mult: -1.1 },
                        Mesh3d(inner_ring_mesh),
                        MeshMaterial3d(inner_ring_mat),
                        Transform::from_xyz(0.0, 0.11, 0.0),
                        NotShadowCaster,
                    ));

                    // ستون نور طلایی ملایم برای دیده شدن فوری آیتم داخل غار
                    root.spawn((
                        Mesh3d(beam_mesh),
                        MeshMaterial3d(beam_mat),
                        Transform::from_xyz(0.0, sf.drop_beam_height * 0.5 + 0.05, 0.0),
                        NotShadowCaster,
                    ));

                    // اخگرها و جرقه‌های طلایی شناور و صعودی اطراف پر
                    for idx in 0..sf.drop_ember_count {
                        root.spawn((
                            SimorghFeatherEmber {
                                index: idx,
                                total: sf.drop_ember_count,
                            },
                            Mesh3d(ember_mesh.clone()),
                            MeshMaterial3d(ember_mat.clone()),
                            Transform::from_xyz(0.0, sf.drop_hover_height, 0.0),
                            NotShadowCaster,
                        ));
                    }
                });
        }
    } else {
        for (ent, _, _, _) in &drop_q {
            safe_despawn(&mut commands, ent);
        }
    }

    // ۳. افکت کامل بازگشت به زندگی پر سیمرغ با شیدر .wesl (ظهور و چرخش پر -> پودر شدن و پخش ذرات -> نور نارنجی پررنگ احیا)
    let dt = time.delta_secs();
    let mut active_reinc: Vec<(usize, Vec3)> = Vec::new();
    if render_state.is_dead && render_state.is_reincarnating {
        if let Some(my_slot) = match_flow.your_slot {
            active_reinc.push((my_slot, render_state.soldier_pos));
        }
    }
    for rp in &remotes.0 {
        if rp.is_visible && rp.is_dead && rp.is_reincarnating {
            active_reinc.push((rp.slot_index, rp.pos));
        }
    }
    let mut seen_slots = std::collections::HashSet::new();
    let mut progress_by_slot: HashMap<usize, f32> = HashMap::new();
    for (ent, mut bc, mut tf) in &mut beacon_q {
        if let Some(&(_, pos)) = active_reinc.iter().find(|&&(s, _)| s == bc.slot_index) {
            seen_slots.insert(bc.slot_index);
            bc.elapsed_secs += dt;
            let progress = (bc.elapsed_secs / bc.total_secs.max(0.1)).clamp(0.0, 1.0);
            progress_by_slot.insert(bc.slot_index, progress);
            tf.translation = pos;

            if let Some(mut fm) = reinc_mats.get_mut(&bc.feather_mat) {
                fm.uniforms.params.x = t;
                fm.uniforms.params.y = progress;
            }
            if let Some(mut am) = reinc_mats.get_mut(&bc.aura_mat) {
                am.uniforms.params.x = t;
                am.uniforms.params.y = progress;
            }
            if let Some(mut pm) = reinc_mats.get_mut(&bc.powder_mat) {
                pm.uniforms.params.x = t;
                pm.uniforms.params.y = progress;
            }
        } else {
            safe_despawn(&mut commands, ent);
        }
    }

    for (rf, mut rtf) in &mut reinc_feather_q {
        if let Some(&progress) = progress_by_slot.get(&rf.slot_index) {
            // شتاب گرفتن چرخش پر قبل از پودر شدن
            let spin = t * sf.reincarnation_feather_spin_speed * (1.0 + progress * 2.2);
            let lift = 1.25 + progress * 1.15;
            rtf.translation = Vec3::Y * lift;
            rtf.rotation = Quat::from_rotation_y(spin) * Quat::from_rotation_z(0.22);
            let s = sf.drop_visual_scale * (1.15 + progress * 0.25);
            rtf.scale = Vec3::splat(s);
        }
    }

    for (pp, mut ptf) in &mut reinc_powder_q {
        if let Some(&progress) = progress_by_slot.get(&pp.slot_index) {
            let burst_p = ((progress - sf.reincarnation_dissolve_start_ratio)
                / (1.0 - sf.reincarnation_dissolve_start_ratio).max(0.1))
            .clamp(0.0, 1.0);
            if burst_p <= 0.001 {
                ptf.scale = Vec3::ZERO;
            } else {
                let eased = 1.0 - (1.0 - burst_p).powi(2);
                let swirl_ang = burst_p * 3.8 + (pp.index as f32 / pp.total.max(1) as f32) * std::f32::consts::TAU;
                let radial = eased * sf.reincarnation_powder_spread_speed * pp.speed;
                let base_origin = Vec3::Y * 1.65;
                let offset = Vec3::new(
                    pp.dir.x * radial + swirl_ang.cos() * 0.35 * burst_p,
                    pp.dir.y * radial * 0.85 + burst_p * 1.1,
                    pp.dir.z * radial + swirl_ang.sin() * 0.35 * burst_p,
                );
                ptf.translation = base_origin + offset;
                let s = (1.0 - burst_p * 0.65).clamp(0.2, 1.0);
                ptf.scale = Vec3::splat(s);
            }
        }
    }

    for (rl, mut light) in &mut reinc_light_q {
        if let Some(&progress) = progress_by_slot.get(&rl.slot_index) {
            // اوج‌گیری نور نارنجی پررنگ همزمان با پودر شدن پر و زنده شدن هیرو از دل نور
            let surge = ((progress - 0.35) / 0.65).clamp(0.0, 1.0);
            let intensity_mult = 0.22 + 0.78 * surge * surge;
            light.intensity = sf.reincarnation_light_intensity * intensity_mult;
        }
    }

    for (slot_idx, pos) in active_reinc {
        if !seen_slots.contains(&slot_idx) {
            let core_v = Vec4::new(
                sf.reincarnation_vfx_core_color_rgb.0,
                sf.reincarnation_vfx_core_color_rgb.1,
                sf.reincarnation_vfx_core_color_rgb.2,
                1.0,
            );
            let edge_v = Vec4::new(
                sf.reincarnation_vfx_edge_color_rgb.0,
                sf.reincarnation_vfx_edge_color_rgb.1,
                sf.reincarnation_vfx_edge_color_rgb.2,
                1.0,
            );
            let glow = sf.reincarnation_vfx_glow_intensity;

            let feather_mat = reinc_mats.add(vfx_client::SimorghReincarnationMaterial {
                uniforms: vfx_client::SimorghReincarnationUniforms {
                    core_color: core_v,
                    edge_color: edge_v,
                    params: Vec4::new(t, 0.0, 0.0, glow),
                },
            });
            let aura_mat = reinc_mats.add(vfx_client::SimorghReincarnationMaterial {
                uniforms: vfx_client::SimorghReincarnationUniforms {
                    core_color: core_v,
                    edge_color: edge_v,
                    params: Vec4::new(t, 0.0, 1.0, glow),
                },
            });
            let powder_mat = reinc_mats.add(vfx_client::SimorghReincarnationMaterial {
                uniforms: vfx_client::SimorghReincarnationUniforms {
                    core_color: core_v,
                    edge_color: edge_v,
                    params: Vec4::new(t, 0.0, 2.0, glow),
                },
            });

            let quill_mesh = meshes.add(Cylinder::new(0.024, 1.24));
            let vane_mesh = meshes.add(Capsule3d::new(0.048, 0.30));
            let crown_mesh = meshes.add(Capsule3d::new(0.08, 0.24));
            let ground_aura_mesh = meshes.add(Plane3d::default().mesh().size(5.2, 5.2));
            let pillar_mesh = meshes.add(Cylinder::new(1.35, 5.2));
            let powder_mesh = meshes.add(Sphere::new(0.075));

            commands
                .spawn((
                    SimorghReincarnationBeaconVisual {
                        slot_index: slot_idx,
                        elapsed_secs: 0.0,
                        total_secs: sf.reincarnation_delay_secs,
                        feather_mat: feather_mat.clone(),
                        aura_mat: aura_mat.clone(),
                        powder_mat: powder_mat.clone(),
                    },
                    Transform::from_translation(pos),
                    Visibility::Visible,
                ))
                .with_children(|root| {
                    // ۱. پر سیمرغ سه‌بعدی چرخان با شیدر پودرشونده (.wesl Mode 0)
                    root.spawn((
                        SimorghReincFeatherBody { slot_index: slot_idx },
                        Transform::from_xyz(0.0, 1.25, 0.0)
                            .with_scale(Vec3::splat(sf.drop_visual_scale * 1.15)),
                        Visibility::Inherited,
                    ))
                    .with_children(|feather| {
                        feather.spawn((
                            Mesh3d(quill_mesh),
                            MeshMaterial3d(feather_mat.clone()),
                            Transform::from_xyz(0.0, -0.04, 0.0),
                            NotShadowCaster,
                        ));
                        let barb_rows: [(f32, f32, f32); 7] = [
                            (-0.34, 0.44, 0.76),
                            (-0.20, 0.68, 0.72),
                            (-0.05, 0.92, 0.68),
                            (0.11, 1.05, 0.64),
                            (0.26, 0.98, 0.60),
                            (0.40, 0.76, 0.54),
                            (0.51, 0.48, 0.46),
                        ];
                        for (y_off, len_scale, angle_rad) in barb_rows {
                            for side in [-1.0_f32, 1.0_f32] {
                                let x_off = side * (0.14 * len_scale + 0.03);
                                feather.spawn((
                                    Mesh3d(vane_mesh.clone()),
                                    MeshMaterial3d(feather_mat.clone()),
                                    Transform::from_xyz(x_off, y_off, 0.0)
                                        .with_rotation(Quat::from_rotation_z(-side * angle_rad))
                                        .with_scale(Vec3::new(0.85, len_scale, 0.24)),
                                    NotShadowCaster,
                                ));
                            }
                        }
                        feather.spawn((
                            Mesh3d(crown_mesh),
                            MeshMaterial3d(feather_mat.clone()),
                            Transform::from_xyz(0.0, 0.60, 0.0)
                                .with_scale(Vec3::new(0.95, 1.05, 0.25)),
                            NotShadowCaster,
                        ));
                    });

                    // ۲. هاله جادویی کف زمین + ستون نور نارنجی پررنگ احیا (.wesl Mode 1)
                    root.spawn((
                        Mesh3d(ground_aura_mesh),
                        MeshMaterial3d(aura_mat.clone()),
                        Transform::from_xyz(0.0, 0.14, 0.0),
                        NotShadowCaster,
                    ));
                    root.spawn((
                        Mesh3d(pillar_mesh),
                        MeshMaterial3d(aura_mat.clone()),
                        Transform::from_xyz(0.0, 2.65, 0.0),
                        NotShadowCaster,
                    ));

                    // ۳. نور نقطه‌ای نارنجی قوی که با زنده شدن هیرو از دل نور اوج می‌گیرد
                    root.spawn((
                        SimorghReincLight { slot_index: slot_idx },
                        PointLight {
                            color: Color::srgb(
                                sf.reincarnation_vfx_core_color_rgb.0,
                                sf.reincarnation_vfx_core_color_rgb.1,
                                sf.reincarnation_vfx_core_color_rgb.2,
                            ),
                            intensity: sf.reincarnation_light_intensity * 0.22,
                            range: sf.reincarnation_light_range,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(0.0, 1.8, 0.0),
                    ));

                    // ۴. ذرات پودر نورانی پر سیمرغ که به اطراف پخش می‌شوند (.wesl Mode 2)
                    let p_count = sf.reincarnation_powder_count.max(1);
                    for i in 0..p_count {
                        let fi = i as f32;
                        let ang = (fi / p_count as f32) * std::f32::consts::TAU + ((i * 29) % 13) as f32 * 0.05;
                        let elev = (((i * 47 + 11) % 100) as f32 / 100.0) * 1.15 - 0.15;
                        let spd = 0.65 + (((i * 61 + 7) % 100) as f32 / 100.0) * 0.75;
                        let dir = Vec3::new(ang.cos(), elev, ang.sin()).normalize_or_zero();
                        root.spawn((
                            SimorghReincPowderParticle {
                                slot_index: slot_idx,
                                index: i,
                                total: p_count,
                                dir,
                                speed: spd,
                            },
                            Mesh3d(powder_mesh.clone()),
                            MeshMaterial3d(powder_mat.clone()),
                            Transform::from_xyz(0.0, 1.65, 0.0).with_scale(Vec3::ZERO),
                            NotShadowCaster,
                        ));
                    }
                });
        }
    }
}

fn sync_active_teleports_visual_system(
    mut commands: Commands,
    mut v: TeleportVisualParams,
    mut cached_illusion_mat: Local<Option<Handle<StandardMaterial>>>,
) {
    if !v.match_flow.is_in_game() {
        for (ent, _, _) in &v.portal_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _) in &v.illusion_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let tp_cfg = &v.items_cfg.teleport;
    if cached_illusion_mat.is_none() {
        let c = tp_cfg.illusion_color_rgba;
        let e = tp_cfg.illusion_emissive_rgb;
        *cached_illusion_mat = Some(v.std_mats.add(StandardMaterial {
            base_color: Color::srgba(c.0, c.1, c.2, c.3),
            emissive: LinearRgba::rgb(e.0, e.1, e.2),
            alpha_mode: AlphaMode::Blend,
            unlit: false,
            ..default()
        }));
    }

    for (ent, pv, _) in &v.portal_q {
        if !v.latest_teleports.0.iter().any(|tp| tp.slot_index == pv.slot_index) {
            safe_despawn(&mut commands, ent);
        }
    }
    for (ent, iv, _) in &v.illusion_q {
        if !v.latest_teleports.0.iter().any(|tp| tp.slot_index == iv.slot_index) {
            safe_despawn(&mut commands, ent);
        }
    }

    let core_col = Vec4::new(
        tp_cfg.portal_core_color_rgb.0,
        tp_cfg.portal_core_color_rgb.1,
        tp_cfg.portal_core_color_rgb.2,
        1.0,
    );
    let edge_col = Vec4::new(
        tp_cfg.portal_edge_color_rgb.0,
        tp_cfg.portal_edge_color_rgb.1,
        tp_cfg.portal_edge_color_rgb.2,
        1.0,
    );
    let ring_size = tp_cfg.portal_radius * 2.2;

    for tp in &v.latest_teleports.0 {
        for is_dest in [false, true] {
            let base_pos = if is_dest { tp.dest_pos } else { tp.origin_pos };
            for is_cylinder in [false, true] {
                let pos = if is_cylinder {
                    base_pos + Vec3::Y * (tp_cfg.portal_height * 0.5)
                } else {
                    base_pos + Vec3::Y * 0.40
                };
                let mut found = false;
                for (_, pv, mut tf) in &mut v.portal_q {
                    if pv.slot_index == tp.slot_index
                        && pv.is_dest == is_dest
                        && pv.is_cylinder == is_cylinder
                    {
                        found = true;
                        tf.translation = pos;
                        if let Some(mut mat) = v.portal_mats.get_mut(&pv.mat_handle) {
                            mat.uniforms.params.z = tp.progress;
                        }
                        break;
                    }
                }
                if !found {
                    let mesh = if is_cylinder {
                        v.mut_meshes.add(Cylinder::new(
                            tp_cfg.portal_radius * 0.85,
                            tp_cfg.portal_height,
                        ))
                    } else {
                        v.mut_meshes
                            .add(Plane3d::default().mesh().size(ring_size, ring_size))
                    };
                    let mode = if is_cylinder { 3.0 } else { 0.0 };
                    let mat_handle = v.portal_mats.add(TeleportPortalMaterial {
                        uniforms: TeleportPortalUniforms {
                            core_color: core_col,
                            edge_color: edge_col,
                            params: Vec4::new(0.0, tp_cfg.portal_bloom_intensity, tp.progress, mode),
                        },
                    });
                    let mut ec = commands.spawn((
                        TeleportPortalVisual {
                            slot_index: tp.slot_index,
                            is_dest,
                            is_cylinder,
                            mat_handle: mat_handle.clone(),
                        },
                        Mesh3d(mesh),
                        MeshMaterial3d(mat_handle),
                        Transform::from_translation(pos),
                        NotShadowCaster,
                    ));
                    if !is_cylinder {
                        ec.with_children(|p_ent| {
                            p_ent.spawn((
                                PointLight {
                                    color: Color::srgb(
                                        tp_cfg.portal_core_color_rgb.0,
                                        tp_cfg.portal_core_color_rgb.1,
                                        tp_cfg.portal_core_color_rgb.2,
                                    ),
                                    intensity: 120_000.0,
                                    range: 8.5,
                                    shadow_maps_enabled: false,
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 1.2, 0.0),
                                NotShadowCaster,
                            ));
                        });
                    }
                }
            }
        }

        let mut found_ill = false;
        for (ill_ent, mut iv, mut tf) in &mut v.illusion_q {
            if iv.slot_index == tp.slot_index {
                found_ill = true;
                tf.translation = tp.dest_pos;
                tf.scale = Vec3::splat(tp.hero_scale);
                let flat_dir = Vec3::new(tp.facing_dir.x, 0.0, tp.facing_dir.z);
                if flat_dir.length_squared() > 1e-4 {
                    tf.rotation = Transform::IDENTITY
                        .looking_to(-flat_dir.normalize(), Vec3::Y)
                        .rotation;
                }

                if !iv.styled {
                    if let Some(ref ill_mat) = *cached_illusion_mat {
                        let mut applied_any = false;
                        for desc in v.children_q.iter_descendants(ill_ent) {
                            if v.mesh_mat_q.get(desc).is_ok() {
                                commands.entity(desc).insert((
                                    MeshMaterial3d(ill_mat.clone()),
                                    NotShadowCaster,
                                    TeleportIllusionStyled,
                                ));
                                applied_any = true;
                            }
                        }
                        if applied_any {
                            iv.styled = true;
                        }
                    }
                }

                if !iv.animated {
                    let cached_opt = v.hero_anim_cache.ensure_loaded(
                        &iv.model_path,
                        &v.asset_server,
                        &v.gltf_assets,
                        &v.clip_assets,
                        &mut v.animation_graphs,
                    );
                    if let Some(assets) = cached_opt {
                        let idle_node = assets.get_or_fallback("rifle_aiming_idle", "idle");
                        for desc in v.children_q.iter_descendants(ill_ent) {
                            if let Ok((graph_opt, mut player, mut trans)) =
                                v.anim_player_q.get_mut(desc)
                            {
                                if graph_opt.map_or(true, |g| g.0 != assets.graph_handle) {
                                    commands
                                        .entity(desc)
                                        .insert(AnimationGraphHandle(assets.graph_handle.clone()));
                                }
                                trans
                                    .play(&mut player, idle_node, Duration::from_millis(80))
                                    .repeat();
                                iv.animated = true;
                            }
                        }
                    }
                }
                break;
            }
        }

        if !found_ill {
            let gltf_scene = v.asset_server.load(format!("{}#Scene0", tp.model_path));
            let flat_dir = Vec3::new(tp.facing_dir.x, 0.0, tp.facing_dir.z);
            let rot = if flat_dir.length_squared() > 1e-4 {
                Transform::IDENTITY
                    .looking_to(-flat_dir.normalize(), Vec3::Y)
                    .rotation
            } else {
                Quat::IDENTITY
            };
            commands.spawn((
                TeleportIllusionVisual {
                    slot_index: tp.slot_index,
                    model_path: tp.model_path.clone(),
                    styled: false,
                    animated: false,
                },
                WorldAssetRoot(gltf_scene),
                Transform::from_translation(tp.dest_pos)
                    .with_scale(Vec3::splat(tp.hero_scale))
                    .with_rotation(rot),
            ));
        }
    }
}


// =============================================================================
// افکت بصری غیب شدن (متریال شفاف آینه‌ای قطره آب برای خود هیرو و هم‌تیمی‌ها)
// =============================================================================

#[derive(Component)]
struct OriginalHeroMaterial(Handle<StandardMaterial>);

fn sync_invisibility_visual_system(
    mut commands: Commands,
    items_cfg: Res<ItemsConfig>,
    match_flow: Res<ClientMatchFlow>,
    hero_hud: Res<LatestHeroSnapshot>,
    remote_players: Res<LatestRemotePlayers>,
    mut std_mats: ResMut<Assets<StandardMaterial>>,
    soldier_q: Query<Entity, With<SoldierMarker>>,
    remote_q: Query<(Entity, &RemotePlayerVisual)>,
    children_q: Query<&Children>,
    mesh_mat_q: Query<(&MeshMaterial3d<StandardMaterial>, Option<&OriginalHeroMaterial>)>,
    mut cached_water_mat: Local<Option<Handle<StandardMaterial>>>,
) {
    if !match_flow.is_in_game() {
        return;
    }

    let sb = &items_cfg.shadow_blade;
    let water_mat = cached_water_mat
        .get_or_insert_with(|| {
            let c = sb.water_glass_color_rgba;
            let e = sb.water_glass_emissive_rgb;
            std_mats.add(StandardMaterial {
                base_color: Color::srgba(c.0, c.1, c.2, c.3),
                emissive: LinearRgba::rgb(e.0, e.1, e.2),
                metallic: sb.water_glass_metallic,
                perceptual_roughness: sb.water_glass_roughness,
                reflectance: 1.0,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })
        })
        .clone();

    let apply_or_restore = |commands: &mut Commands, root_ent: Entity, invisible: bool| {
        for desc in children_q.iter_descendants(root_ent) {
            if let Ok((cur_mat, orig_opt)) = mesh_mat_q.get(desc) {
                if invisible {
                    if cur_mat.0 != water_mat {
                        if orig_opt.is_none() {
                            commands
                                .entity(desc)
                                .insert(OriginalHeroMaterial(cur_mat.0.clone()));
                        }
                        commands
                            .entity(desc)
                            .insert(MeshMaterial3d(water_mat.clone()));
                    }
                } else if let Some(orig) = orig_opt {
                    if cur_mat.0 != orig.0 {
                        commands
                            .entity(desc)
                            .insert(MeshMaterial3d(orig.0.clone()));
                    }
                }
            }
        }
    };

    if let Ok(local_ent) = soldier_q.single() {
        apply_or_restore(&mut commands, local_ent, hero_hud.0.is_invisible);
    }

    for (rem_ent, rem_vis) in &remote_q {
        let is_invis = remote_players
            .0
            .iter()
            .find(|rp| rp.slot_index == rem_vis.slot_index)
            .is_some_and(|rp| rp.is_invisible);
        apply_or_restore(&mut commands, rem_ent, is_invis);
    }
}

#[inline]
fn safe_despawn(commands: &mut Commands, entity: Entity) {
    commands.queue(move |world: &mut World| {
        if let Ok(em) = world.get_entity_mut(entity) {
            em.despawn();
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GpuBackendChoice {
    AutoVulkanFirst,
    Dx12,
    EnvOverride,
}

#[derive(Resource)]
struct GpuStartupGuard {
    choice: GpuBackendChoice,
    gpu_signature: String,
    frames_rendered: u32,
    committed: bool,
}

fn gpu_state_file_path() -> std::path::PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(local_app_data).join("moba_client");
        let _ = std::fs::create_dir_all(&dir);
        return dir.join("gpu_backend_state.txt");
    }
    std::env::temp_dir().join("moba_client_gpu_backend_state.txt")
}

fn write_gpu_state_file(status: &str, gpu_signature: &str) {
    let path = gpu_state_file_path();
    let payload = format!("status={}\nsig={}\n", status, gpu_signature);
    let _ = std::fs::write(path, payload);
}

#[cfg(target_os = "windows")]
fn read_gpu_state_file() -> Option<(String, String)> {
    let content = std::fs::read_to_string(gpu_state_file_path()).ok()?;
    let mut status = None;
    let mut sig = String::new();
    for line in content.lines() {
        if let Some(v) = line.strip_prefix("status=") {
            status = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("sig=") {
            sig = v.trim().to_string();
        }
    }
    Some((status?, sig))
}

#[cfg(target_os = "windows")]
fn detect_windows_gpu_adapters() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
            "/s",
            "/v",
            "DriverDesc",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(out) = output else {
        return Vec::new();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut adapters = Vec::new();
    for line in stdout.lines() {
        if let Some(idx) = line.find("REG_SZ") {
            let name = line[idx + "REG_SZ".len()..].trim();
            if !name.is_empty() && !adapters.iter().any(|existing: &String| existing.eq_ignore_ascii_case(name)) {
                adapters.push(name.to_string());
            }
        }
    }
    adapters.sort();
    adapters
}

#[cfg(target_os = "windows")]
fn is_discrete_gpu_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("quadro")
        || lower.contains(" rtx ")
        || lower.contains(" gtx ")
        || lower.contains("radeon rx")
        || lower.contains("radeon pro")
        || lower.contains("radeon r9")
        || lower.contains("radeon r7")
        || lower.contains("radeon hd")
        || lower.contains("radeon vii")
        || lower.contains("firepro")
        || lower.contains("intel(r) arc")
        || lower.contains("intel arc")
}

#[cfg(target_os = "windows")]
fn is_legacy_intel_igpu_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if !lower.contains("intel") {
        return false;
    }
    // Covers legacy Intel HD Graphics (2000/3000/4000/4400/4600/500/510/515/520/530/540/550/580/610/620/630/5000/5500)
    // while keeping modern Intel UHD / Iris Xe / Arc on Vulkan by default.
    (lower.contains("hd graphics") && !lower.contains("uhd graphics"))
        || lower.contains("gma ")
        || lower.contains("express chipset")
}

fn build_wgpu_settings_with_guard() -> (WgpuSettings, GpuStartupGuard) {
    #[allow(unused_mut)]
    let mut wgpu_settings = WgpuSettings {
        power_preference: PowerPreference::HighPerformance,
        ..default()
    };

    if std::env::var_os("WGPU_BACKEND").is_some() {
        return (
            wgpu_settings,
            GpuStartupGuard {
                choice: GpuBackendChoice::EnvOverride,
                gpu_signature: String::new(),
                frames_rendered: 0,
                committed: true,
            },
        );
    }

    #[cfg(target_os = "windows")]
    {
        use bevy::render::settings::Backends;

        let adapters = detect_windows_gpu_adapters();
        let gpu_signature = adapters.join(" | ");
        let has_discrete = adapters.iter().any(|a| is_discrete_gpu_name(a));
        let only_legacy_intel = !has_discrete
            && !adapters.is_empty()
            && adapters.iter().all(|a| {
                is_legacy_intel_igpu_name(a)
                    || a.to_ascii_lowercase().contains("microsoft basic")
            });

        let mut choice = if only_legacy_intel {
            GpuBackendChoice::Dx12
        } else {
            GpuBackendChoice::AutoVulkanFirst
        };

        if let Some((prev_status, prev_sig)) = read_gpu_state_file() {
            if prev_sig == gpu_signature {
                match prev_status.as_str() {
                    "PREFER_DX12" => {
                        choice = GpuBackendChoice::Dx12;
                    }
                    "INIT_STARTED:vulkan" => {
                        // Previous launch crashed during Vulkan init before rendering frames;
                        // automatically recover by switching to DX12.
                        choice = GpuBackendChoice::Dx12;
                    }
                    "INIT_STARTED:dx12" => {
                        // Previous launch failed on DX12; fall back to Vulkan/auto.
                        choice = GpuBackendChoice::AutoVulkanFirst;
                    }
                    _ => {}
                }
            }
        }

        match choice {
            GpuBackendChoice::Dx12 => {
                wgpu_settings.backends = Some(Backends::DX12);
                write_gpu_state_file("INIT_STARTED:dx12", &gpu_signature);
            }
            GpuBackendChoice::AutoVulkanFirst => {
                // Prefer Vulkan for maximum FPS; automatically falls back to DX12 if no Vulkan ICD exists.
                wgpu_settings.backends = Some(Backends::VULKAN | Backends::DX12);
                write_gpu_state_file("INIT_STARTED:vulkan", &gpu_signature);
            }
            GpuBackendChoice::EnvOverride => {}
        }

        return (
            wgpu_settings,
            GpuStartupGuard {
                choice,
                gpu_signature,
                frames_rendered: 0,
                committed: false,
            },
        );
    }

    #[cfg(not(target_os = "windows"))]
    {
        (
            wgpu_settings,
            GpuStartupGuard {
                choice: GpuBackendChoice::AutoVulkanFirst,
                gpu_signature: String::new(),
                frames_rendered: 0,
                committed: true,
            },
        )
    }
}

fn gpu_startup_guard_system(mut guard: ResMut<GpuStartupGuard>) {
    if guard.committed {
        return;
    }
    guard.frames_rendered = guard.frames_rendered.saturating_add(1);
    if guard.frames_rendered >= 15 {
        match guard.choice {
            GpuBackendChoice::Dx12 => {
                write_gpu_state_file("PREFER_DX12", &guard.gpu_signature);
            }
            GpuBackendChoice::AutoVulkanFirst => {
                write_gpu_state_file("INIT_OK:vulkan", &guard.gpu_signature);
            }
            GpuBackendChoice::EnvOverride => {}
        }
        guard.committed = true;
    }
}
fn sync_tactical_aura_snapshots_system(
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    hero_hud: Res<LatestHeroSnapshot>,
    remote_players: Res<LatestRemotePlayers>,
    muzzle_q: Query<&GlobalTransform, With<MuzzlePoint>>,
    mut aura_sync: ResMut<vfx_client::TacticalAuraSyncState>,
) {
    aura_sync.heroes.clear();
    if !match_flow.is_in_game() {
        return;
    }
    let fallback_fwd = config.fx.momentum_vfx.muzzle_fallback_forward;
    if let Some(my_slot) = match_flow.your_slot {
        let local_muzzle_pos = muzzle_q
            .single()
            .ok()
            .map(|gt| gt.translation())
            .unwrap_or_else(|| {
                render_state.soldier_pos
                    + Vec3::Y * (config.combat.fallback_muzzle_offset_y * hero_hud.0.hero_scale)
                    + render_state.soldier_facing_dir.normalize_or_zero()
                        * (fallback_fwd * hero_hud.0.hero_scale)
            });
        aura_sync.heroes.push(vfx_client::HeroTacticalAuraSnapshot {
            slot_index: my_slot,
            pos: render_state.soldier_pos,
            hero_scale: hero_hud.0.hero_scale,
            is_dead: render_state.is_dead,
            is_reflect_armor_active: hero_hud.0.is_reflect_armor_active,
            is_bullet_immune: hero_hud.0.is_bullet_immune,
            is_cryo_debuffed: hero_hud.0.is_cryo_debuffed,
            is_null_muted: hero_hud.0.is_null_muted,
            is_sonar_revealed: hero_hud.0.is_sonar_revealed,
            is_target_tracked: hero_hud.0.is_target_tracked,
            vision_steal_debuff_stacks: hero_hud.0.vision_steal_debuff_stacks,
            vision_steal_buff_stacks: hero_hud.0.vision_steal_buff_stacks,
            blast_mark_stacks: hero_hud.0.blast_mark_stacks,
            pistol_slow_stacks: hero_hud.0.pistol_slow_stacks,
            static_conduit_stacks: hero_hud.0.static_conduit_stacks,
            cauterize_stacks: hero_hud.0.cauterize_stacks,
            momentum_buff_stacks: hero_hud.0.momentum_buff_stacks,
            magnetic_lock_stacks: hero_hud.0.magnetic_lock_stacks,
            magnetic_owned_max_stacks: hero_hud.0.magnetic_owned_max_stacks,
            tremor_stacks: hero_hud.0.tremor_stacks,
            muzzle_pos: local_muzzle_pos,
        });
    }
    for rp in &remote_players.0 {
        if !rp.is_visible {
            continue;
        }
        let remote_muzzle_pos = rp.pos
            + Vec3::Y * (config.combat.fallback_muzzle_offset_y * rp.hero_scale)
            + rp.facing_dir.normalize_or_zero() * (fallback_fwd * rp.hero_scale);
        aura_sync.heroes.push(vfx_client::HeroTacticalAuraSnapshot {
            slot_index: rp.slot_index,
            pos: rp.pos,
            hero_scale: rp.hero_scale,
            is_dead: rp.is_dead,
            is_reflect_armor_active: rp.is_reflect_armor_active,
            is_bullet_immune: rp.is_bullet_immune,
            is_cryo_debuffed: rp.is_cryo_debuffed,
            is_null_muted: rp.is_null_muted,
            is_sonar_revealed: rp.is_sonar_revealed,
            is_target_tracked: rp.is_target_tracked,
            vision_steal_debuff_stacks: rp.vision_steal_debuff_stacks,
            vision_steal_buff_stacks: rp.vision_steal_buff_stacks,
            blast_mark_stacks: rp.blast_mark_stacks,
            pistol_slow_stacks: rp.pistol_slow_stacks,
            static_conduit_stacks: rp.static_conduit_stacks,
            cauterize_stacks: rp.cauterize_stacks,
            momentum_buff_stacks: rp.momentum_buff_stacks,
            magnetic_lock_stacks: rp.magnetic_lock_stacks,
            magnetic_owned_max_stacks: rp.magnetic_owned_max_stacks,
            tremor_stacks: rp.tremor_stacks,
            muzzle_pos: remote_muzzle_pos,
        });
    }
}

fn sync_biome_walkers_system(
    match_flow: Res<ClientMatchFlow>,
    render_state: Res<ClientRenderState>,
    remote_players: Res<LatestRemotePlayers>,
    creeps: Res<LatestCreeps>,
    mut walkers: ResMut<vfx_client::BiomeWalkersState>,
) {
    walkers.walkers.clear();
    if !match_flow.is_in_game() {
        return;
    }
    if let Some(my_slot) = match_flow.your_slot {
        if !render_state.is_dead && my_slot != usize::MAX {
            walkers.walkers.push(vfx_client::BiomeWalkerSnapshot {
                id: 1_000_000u64.saturating_add(my_slot as u64),
                pos: render_state.soldier_pos,
            });
        }
    }
    for rp in &remote_players.0 {
        if !rp.is_visible || rp.is_dead {
            continue;
        }
        walkers.walkers.push(vfx_client::BiomeWalkerSnapshot {
            id: 2_000_000 + rp.slot_index as u64,
            pos: rp.pos,
        });
    }
    for creep in &creeps.0 {
        if !creep.is_visible || creep.is_dead {
            continue;
        }
        walkers.walkers.push(vfx_client::BiomeWalkerSnapshot {
            id: 3_000_000 + creep.id,
            pos: creep.pos,
        });
    }
}


// ============================================================================
//  IN-GAME ONLINE SPECTATOR MODE (DOTA 2-STYLE BROADCAST DOCK, TIMELINE & FOW)
// ============================================================================

#[derive(Resource, Debug, Clone)]
struct ClientSpectatorState {
    is_spectator: bool,
    camera_mode: SpectatorCameraMode,
    chase_slot_index: Option<usize>,
    directed_focus_slot: Option<usize>,
    directed_switch_cooldown: f32,
    zoom_distance: f32,
    playback: Option<SpectatorPlaybackSnapshot>,
    last_fog_mode: Option<SpectatorFogMode>,
    last_fog_mask: Vec<u8>,
    is_scrubbing_timeline: bool,
}

impl Default for ClientSpectatorState {
    fn default() -> Self {
        Self {
            is_spectator: false,
            camera_mode: SpectatorCameraMode::FreeCamera,
            chase_slot_index: None,
            directed_focus_slot: None,
            directed_switch_cooldown: 0.0,
            zoom_distance: 28.9,
            playback: None,
            last_fog_mode: None,
            last_fog_mask: Vec::new(),
            is_scrubbing_timeline: false,
        }
    }
}

#[derive(Component)]
struct SpectatorHudRoot;

#[derive(Component)]
struct SpectatorLivePillText;

#[derive(Component)]
struct SpectatorStatusDot;

#[derive(Component)]
struct SpectatorCameraInfoText;

#[derive(Component)]
struct SpectatorTimelineTrack;

#[derive(Component)]
struct SpectatorTimelineFill;

#[derive(Component)]
struct SpectatorTimelineTimeText;

#[derive(Component)]
struct SpectatorTimelineLiveText;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum SpectatorActionBtn {
    RewindStep,
    TogglePause,
    ForwardStep,
    JumpLive,
    SetSpeed(f32),
    SetFog(SpectatorFogMode),
    SetCamera(SpectatorCameraMode),
    CycleNextHero,
}

#[derive(Component)]
struct SpectatorPauseBtnLabel;

fn format_mm_ss(secs: f32) -> String {
    let total = secs.max(0.0) as u32;
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn spawn_spectator_hud_ui(commands: &mut Commands, config: &GameConfig) {
    let seek_secs = config.spectator.seek_step_secs.round() as i32;
    let speeds = config.spectator.playback_speeds.clone();

    commands
        .spawn((
            SpectatorHudRoot,
            GlobalZIndex(205),
            Node {
                position_type: PositionType::Absolute,
                top: px(0.0),
                left: px(0.0),
                width: percent(100.0),
                height: percent(100.0),
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            // Unified Dota 2-Style Top-Right Spectator Panel (positioned cleanly below the Ping/FPS telemetry box)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(74.0),
                    right: px(14.0),
                    width: px(376.0),
                    padding: UiRect::axes(px(12.0), px(10.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(7.0),
                    border: UiRect::all(px(1.5)),
                    border_radius: BorderRadius::all(px(10.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.24, 0.76, 0.96, 0.78)),
                BackgroundColor(Color::srgba(0.03, 0.06, 0.11, 0.92)),
            ))
            .with_children(|panel| {
                // Header: Live status dot + Viewers + Delay
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(7.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            SpectatorStatusDot,
                            Node {
                                width: px(9.0),
                                height: px(9.0),
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.96, 0.24, 0.28)),
                        ));
                        row.spawn((
                            SpectatorLivePillText,
                            Text::new("LIVE SPECTATE | VIEWERS: 1 | DELAY: 0s"),
                            TextFont {
                                font_size: FontSize::Px(11.5),
                                ..default()
                            },
                            TextColor(Color::srgb(0.94, 0.97, 1.0)),
                        ));
                    });

                // Sub-header: Camera & Zoom Info
                panel.spawn((
                    SpectatorCameraInfoText,
                    Text::new("CAM: FREE CAM | ZOOM: 1.00x"),
                    TextFont {
                        font_size: FontSize::Px(10.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.64, 0.80, 0.94)),
                ));

                // Timeline Scrubber Row
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(8.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            SpectatorTimelineTimeText,
                            Text::new("00:00"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.94, 0.96, 1.0)),
                        ));

                        row.spawn((
                            SpectatorTimelineTrack,
                            UiButton,
                            Hovered::default(),
                            RelativeCursorPosition::default(),
                            Node {
                                flex_grow: 1.0,
                                height: px(12.0),
                                border: UiRect::all(px(1.0)),
                                border_radius: BorderRadius::all(px(6.0)),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.32, 0.58, 0.80, 0.88)),
                            BackgroundColor(Color::srgba(0.08, 0.13, 0.20, 0.96)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                SpectatorTimelineFill,
                                Node {
                                    width: percent(100.0),
                                    height: percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.20, 0.80, 0.98)),
                            ));
                        });

                        row.spawn((
                            SpectatorTimelineLiveText,
                            Text::new("LIVE 00:00"),
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.45, 0.94, 0.65)),
                        ));
                    });

                let spawn_chip = |parent: &mut ChildSpawnerCommands,
                                  action: SpectatorActionBtn,
                                  label: String,
                                  is_pause_label: bool| {
                    parent
                        .spawn((
                            UiButton,
                            Hovered::default(),
                            action,
                            Node {
                                flex_grow: 1.0,
                                padding: UiRect::axes(px(6.0), px(5.0)),
                                border: UiRect::all(px(1.0)),
                                border_radius: BorderRadius::all(px(6.0)),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::Center,
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.32, 0.44, 0.60, 0.85)),
                            BackgroundColor(Color::srgba(0.09, 0.14, 0.22, 0.92)),
                        ))
                        .with_children(|btn| {
                            if is_pause_label {
                                btn.spawn((
                                    SpectatorPauseBtnLabel,
                                    Text::new(label),
                                    TextFont {
                                        font_size: FontSize::Px(10.5),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            } else {
                                btn.spawn((
                                    Text::new(label),
                                    TextFont {
                                        font_size: FontSize::Px(10.5),
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            }
                        });
                };

                // Row 1: Playback Transport (-10s, PAUSE/PLAY, +10s, LIVE)
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(5.0),
                        ..default()
                    })
                    .with_children(|grp| {
                        spawn_chip(grp, SpectatorActionBtn::RewindStep, format!("-{}s", seek_secs), false);
                        spawn_chip(grp, SpectatorActionBtn::TogglePause, "PAUSE".to_string(), true);
                        spawn_chip(grp, SpectatorActionBtn::ForwardStep, format!("+{}s", seek_secs), false);
                        spawn_chip(grp, SpectatorActionBtn::JumpLive, "LIVE".to_string(), false);
                    });

                // Row 2: Playback Speeds (from config.spectator.playback_speeds)
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(4.0),
                        ..default()
                    })
                    .with_children(|grp| {
                        for spd in &speeds {
                            let label = if (*spd - spd.round()).abs() < 0.01 {
                                format!("{}x", spd.round() as i32)
                            } else {
                                format!("{:.2}", spd)
                                    .trim_end_matches('0')
                                    .trim_end_matches('.')
                                    .to_string()
                                    + "x"
                            };
                            spawn_chip(grp, SpectatorActionBtn::SetSpeed(*spd), label, false);
                        }
                    });

                // Row 3: 3-Mode Fog of War (F1 / F2 / F3)
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(5.0),
                        ..default()
                    })
                    .with_children(|grp| {
                        spawn_chip(grp, SpectatorActionBtn::SetFog(SpectatorFogMode::AllVision), "ALL FOW (F1)".to_string(), false);
                        spawn_chip(grp, SpectatorActionBtn::SetFog(SpectatorFogMode::TeamDawn), "DAWN (F2)".to_string(), false);
                        spawn_chip(grp, SpectatorActionBtn::SetFog(SpectatorFogMode::TeamDusk), "DUSK (F3)".to_string(), false);
                    });

                // Row 4: Camera Modes (FREE / DIRECTED / HERO CHASE)
                panel
                    .spawn(Node {
                        width: percent(100.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: px(5.0),
                        ..default()
                    })
                    .with_children(|grp| {
                        spawn_chip(grp, SpectatorActionBtn::SetCamera(SpectatorCameraMode::FreeCamera), "FREE CAM".to_string(), false);
                        spawn_chip(grp, SpectatorActionBtn::SetCamera(SpectatorCameraMode::Directed), "DIRECTED".to_string(), false);
                        spawn_chip(grp, SpectatorActionBtn::CycleNextHero, "HERO (TAB)".to_string(), false);
                    });

                // Compact Hotkey Hint Footer
                panel.spawn((
                    Text::new("WASD/EDGE: PAN | SCROLL: ZOOM | SPACE: PAUSE | `: SCORE"),
                    TextFont {
                        font_size: FontSize::Px(9.5),
                        ..default()
                    },
                    TextColor(Color::srgb(0.52, 0.64, 0.78)),
                ));
            });
        });
}

fn send_spectator_lobby_msg(net: &mut ClientNetwork, msg: &ClientLobbyMessage) {
    if net.client.is_connected() {
        if let Ok(bytes) = bincode::serialize(msg) {
            net.client.send_message(CHANNEL_RELIABLE_LOBBY, bytes);
        }
    }
}

#[derive(SystemParam)]
struct SpectatorHudQueries<'w, 's> {
    root_q: Query<'w, 's, &'static mut Node, With<SpectatorHudRoot>>,
    pill_text_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<SpectatorLivePillText>,
            Without<SpectatorCameraInfoText>,
            Without<SpectatorTimelineTimeText>,
            Without<SpectatorTimelineLiveText>,
            Without<SpectatorPauseBtnLabel>,
        ),
    >,
    cam_text_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<SpectatorCameraInfoText>,
            Without<SpectatorLivePillText>,
            Without<SpectatorTimelineTimeText>,
            Without<SpectatorTimelineLiveText>,
            Without<SpectatorPauseBtnLabel>,
        ),
    >,
    time_text_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<SpectatorTimelineTimeText>,
            Without<SpectatorLivePillText>,
            Without<SpectatorCameraInfoText>,
            Without<SpectatorTimelineLiveText>,
            Without<SpectatorPauseBtnLabel>,
        ),
    >,
    live_text_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<SpectatorTimelineLiveText>,
            Without<SpectatorLivePillText>,
            Without<SpectatorCameraInfoText>,
            Without<SpectatorTimelineTimeText>,
            Without<SpectatorPauseBtnLabel>,
        ),
    >,
    pause_label_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<SpectatorPauseBtnLabel>,
            Without<SpectatorLivePillText>,
            Without<SpectatorCameraInfoText>,
            Without<SpectatorTimelineTimeText>,
            Without<SpectatorTimelineLiveText>,
        ),
    >,
    dot_q: Query<'w, 's, &'static mut BackgroundColor, (With<SpectatorStatusDot>, Without<SpectatorActionBtn>)>,
    track_q: Query<'w, 's, (&'static Hovered, &'static RelativeCursorPosition), With<SpectatorTimelineTrack>>,
    fill_q: Query<'w, 's, &'static mut Node, (With<SpectatorTimelineFill>, Without<SpectatorHudRoot>)>,
    btn_q: Query<
        'w,
        's,
        (&'static SpectatorActionBtn, &'static Hovered, &'static mut BackgroundColor, &'static mut BorderColor),
        Without<SpectatorStatusDot>,
    >,
}

#[allow(clippy::too_many_arguments)]
fn spectator_controls_and_hud_system(
    config: Res<GameConfig>,
    match_flow: Res<ClientMatchFlow>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    remote_players: Res<LatestRemotePlayers>,
    mut inspected: ResMut<InspectedUnit>,
    mut net: ResMut<ClientNetwork>,
    mut spectator: ResMut<ClientSpectatorState>,
    mut q: SpectatorHudQueries,
) {
    let Ok(mut root_node) = q.root_q.single_mut() else {
        return;
    };

    if !spectator.is_spectator || !match_flow.is_in_game() {
        if root_node.display != Display::None {
            root_node.display = Display::None;
        }
        spectator.is_scrubbing_timeline = false;
        return;
    }

    if root_node.display != Display::Flex {
        root_node.display = Display::Flex;
    }

    // Keep bottom-left Hero Info Capsule populated with the chased/directed/first hero while spectating
    let preferred_slot = match spectator.camera_mode {
        SpectatorCameraMode::HeroChase => spectator.chase_slot_index,
        SpectatorCameraMode::Directed => spectator.directed_focus_slot,
        SpectatorCameraMode::FreeCamera => None,
    };
    if let Some(slot) = preferred_slot {
        if *inspected != InspectedUnit::RemoteHero(slot)
            && remote_players.0.iter().any(|r| r.slot_index == slot)
        {
            *inspected = InspectedUnit::RemoteHero(slot);
        }
    } else if matches!(*inspected, InspectedUnit::OwnHero | InspectedUnit::OwnCourier) {
        if let Some(first_rp) = remote_players.0.first() {
            *inspected = InspectedUnit::RemoteHero(first_rp.slot_index);
        }
    }

    let pb = spectator.playback.clone();
    let cur_t = pb.as_ref().map(|p| p.current_time_secs).unwrap_or(0.0);
    let min_t = pb.as_ref().map(|p| p.min_time_secs).unwrap_or(0.0);
    let max_t = pb.as_ref().map(|p| p.max_live_time_secs).unwrap_or(0.0).max(min_t);
    let is_paused = pb.as_ref().map(|p| p.is_paused).unwrap_or(false);
    let cur_speed = pb.as_ref().map(|p| p.playback_speed).unwrap_or(1.0);
    let cur_fog = pb
        .as_ref()
        .map(|p| p.fog_mode)
        .unwrap_or(SpectatorFogMode::AllVision);
    let delay_secs = pb.as_ref().map(|p| p.delay_secs).unwrap_or(0.0);
    let viewers = pb.as_ref().map(|p| p.spectator_count).unwrap_or(1);
    let is_at_live = !is_paused && (max_t - cur_t) <= 2.5;

    // Keyboard hotkeys for spectator mode
    if keys.just_pressed(KeyCode::Space) {
        send_spectator_lobby_msg(&mut net, &ClientLobbyMessage::SpectatorTogglePause);
    }
    if keys.just_pressed(KeyCode::F1) {
        send_spectator_lobby_msg(
            &mut net,
            &ClientLobbyMessage::SpectatorSetFogMode {
                mode: SpectatorFogMode::AllVision,
            },
        );
    }
    if keys.just_pressed(KeyCode::F2) {
        send_spectator_lobby_msg(
            &mut net,
            &ClientLobbyMessage::SpectatorSetFogMode {
                mode: SpectatorFogMode::TeamDawn,
            },
        );
    }
    if keys.just_pressed(KeyCode::F3) {
        send_spectator_lobby_msg(
            &mut net,
            &ClientLobbyMessage::SpectatorSetFogMode {
                mode: SpectatorFogMode::TeamDusk,
            },
        );
    }
    if keys.just_pressed(KeyCode::Tab) {
        if !remote_players.0.is_empty() {
            let mut slots: Vec<usize> = remote_players.0.iter().map(|r| r.slot_index).collect();
            slots.sort_unstable();
            let next_slot = match spectator.chase_slot_index.and_then(|cur| slots.iter().position(|&s| s == cur)) {
                Some(idx) => slots[(idx + 1) % slots.len()],
                None => slots[0],
            };
            spectator.chase_slot_index = Some(next_slot);
            spectator.camera_mode = SpectatorCameraMode::HeroChase;
        }
    }

    // Timeline scrubbing
    if !mouse.pressed(MouseButton::Left) {
        spectator.is_scrubbing_timeline = false;
    }
    if let Ok((hovered, rel_pos)) = q.track_q.single() {
        if hovered.get() && mouse.just_pressed(MouseButton::Left) {
            spectator.is_scrubbing_timeline = true;
        }
        if spectator.is_scrubbing_timeline {
            if let Some(norm) = rel_pos.normalized {
                let frac = (norm.x + 0.5).clamp(0.0, 1.0);
                let target_t = min_t + (max_t - min_t) * frac;
                send_spectator_lobby_msg(
                    &mut net,
                    &ClientLobbyMessage::SpectatorSeekTo {
                        target_time_secs: target_t,
                    },
                );
            }
        }
    }

    // Button interactions + visual highlights
    let clicked = mouse.just_pressed(MouseButton::Left);
    for (action, hovered, mut bg, mut border) in &mut q.btn_q {
        let is_active = match *action {
            SpectatorActionBtn::TogglePause => is_paused,
            SpectatorActionBtn::JumpLive => is_at_live,
            SpectatorActionBtn::SetSpeed(s) => (cur_speed - s).abs() < 0.02,
            SpectatorActionBtn::SetFog(m) => cur_fog == m,
            SpectatorActionBtn::SetCamera(cm) => spectator.camera_mode == cm,
            SpectatorActionBtn::CycleNextHero => spectator.camera_mode == SpectatorCameraMode::HeroChase,
            _ => false,
        };

        if is_active {
            bg.0 = Color::srgba(0.14, 0.44, 0.64, 0.96);
            *border = BorderColor::all(Color::srgb(0.32, 0.86, 1.0));
        } else if hovered.get() {
            bg.0 = Color::srgba(0.18, 0.26, 0.38, 0.96);
            *border = BorderColor::all(Color::srgba(0.55, 0.78, 0.96, 0.95));
        } else {
            bg.0 = Color::srgba(0.09, 0.14, 0.22, 0.92);
            *border = BorderColor::all(Color::srgba(0.32, 0.44, 0.60, 0.85));
        }

        if hovered.get() && clicked {
            match *action {
                SpectatorActionBtn::RewindStep => {
                    let target_t = (cur_t - config.spectator.seek_step_secs).max(min_t);
                    send_spectator_lobby_msg(
                        &mut net,
                        &ClientLobbyMessage::SpectatorSeekTo {
                            target_time_secs: target_t,
                        },
                    );
                }
                SpectatorActionBtn::ForwardStep => {
                    let target_t = (cur_t + config.spectator.seek_step_secs).min(max_t);
                    send_spectator_lobby_msg(
                        &mut net,
                        &ClientLobbyMessage::SpectatorSeekTo {
                            target_time_secs: target_t,
                        },
                    );
                }
                SpectatorActionBtn::TogglePause => {
                    send_spectator_lobby_msg(&mut net, &ClientLobbyMessage::SpectatorTogglePause);
                }
                SpectatorActionBtn::JumpLive => {
                    send_spectator_lobby_msg(&mut net, &ClientLobbyMessage::SpectatorJumpLive);
                }
                SpectatorActionBtn::SetSpeed(speed) => {
                    send_spectator_lobby_msg(&mut net, &ClientLobbyMessage::SpectatorSetSpeed { speed });
                }
                SpectatorActionBtn::SetFog(mode) => {
                    send_spectator_lobby_msg(&mut net, &ClientLobbyMessage::SpectatorSetFogMode { mode });
                }
                SpectatorActionBtn::SetCamera(cm) => {
                    spectator.camera_mode = cm;
                }
                SpectatorActionBtn::CycleNextHero => {
                    if !remote_players.0.is_empty() {
                        let mut slots: Vec<usize> = remote_players.0.iter().map(|r| r.slot_index).collect();
                        slots.sort_unstable();
                        let next_slot = match spectator
                            .chase_slot_index
                            .and_then(|cur| slots.iter().position(|&s| s == cur))
                        {
                            Some(idx) => slots[(idx + 1) % slots.len()],
                            None => slots[0],
                        };
                        spectator.chase_slot_index = Some(next_slot);
                        spectator.camera_mode = SpectatorCameraMode::HeroChase;
                    }
                }
            }
        }
    }

    // Update UI text & progress bar only when values actually change (avoids 60 FPS UI text relayout)
    if let Ok(mut fill_node) = q.fill_q.single_mut() {
        let span = (max_t - min_t).max(0.01);
        let pct = (((cur_t - min_t) / span).clamp(0.0, 1.0)) * 100.0;
        let next_w = percent(pct);
        if fill_node.width != next_w {
            fill_node.width = next_w;
        }
    }
    if let Ok(mut txt) = q.time_text_q.single_mut() {
        let next = format_mm_ss(cur_t);
        if **txt != next {
            **txt = next;
        }
    }
    if let Ok(mut txt) = q.live_text_q.single_mut() {
        let next = format!("LIVE {}", format_mm_ss(max_t));
        if **txt != next {
            **txt = next;
        }
    }
    if let Ok(mut txt) = q.pause_label_q.single_mut() {
        let next = if is_paused { "PLAY" } else { "PAUSE" };
        if txt.as_str() != next {
            **txt = next.to_string();
        }
    }
    if let Ok(mut dot_bg) = q.dot_q.single_mut() {
        let next_col = if is_paused {
            Color::srgb(0.32, 0.72, 0.98)
        } else if is_at_live {
            Color::srgb(0.96, 0.24, 0.28)
        } else {
            Color::srgb(0.98, 0.72, 0.20)
        };
        if dot_bg.0 != next_col {
            dot_bg.0 = next_col;
        }
    }
    if let Ok(mut txt) = q.pill_text_q.single_mut() {
        let state_str = if is_paused {
            "PAUSED"
        } else if is_at_live {
            "LIVE SPECTATE"
        } else {
            "REWIND"
        };
        let fog_str = match cur_fog {
            SpectatorFogMode::AllVision => "ALL FOW",
            SpectatorFogMode::TeamDawn => "DAWN FOW",
            SpectatorFogMode::TeamDusk => "DUSK FOW",
        };
        let next = format!(
            "{} | {} | {:.2}x | VIEWERS: {} | DELAY: {}s",
            state_str,
            fog_str,
            cur_speed,
            viewers,
            delay_secs.round() as u32
        );
        if **txt != next {
            **txt = next;
        }
    }
    if let Ok(mut txt) = q.cam_text_q.single_mut() {
        let cam_label = match spectator.camera_mode {
            SpectatorCameraMode::FreeCamera => "FREE CAM".to_string(),
            SpectatorCameraMode::Directed => "DIRECTED".to_string(),
            SpectatorCameraMode::HeroChase => {
                let hero_name = spectator
                    .chase_slot_index
                    .and_then(|slot| remote_players.0.iter().find(|r| r.slot_index == slot))
                    .map(|r| r.display_name.clone())
                    .unwrap_or_else(|| "HERO".to_string());
                format!("CHASE: {}", hero_name)
            }
        };
        let base_cam_dist = Vec3::new(
            config.camera.offset.0,
            config.camera.offset.1,
            config.camera.offset.2,
        )
        .length()
        .max(0.01);
        let zoom_ratio = spectator.zoom_distance / base_cam_dist;
        let next = format!(
            "CAM: {} | ZOOM: {:.2}x ({:.1}m)",
            cam_label, zoom_ratio, spectator.zoom_distance
        );
        if **txt != next {
            **txt = next;
        }
    }
}

// =============================================================================
// سیستم پیش‌نمایش قوسی و شعاع انفجار نارنجک (F -> پیش‌نمایش، کلیک چپ -> پرتاب)
// =============================================================================

#[derive(Resource, Default)]
struct GrenadePreviewState {
    active: bool,
    confirm_throw_this_frame: bool,
    suppress_fire_this_frame: bool,
    wait_left_release_after_confirm: bool,
    suppress_right_click_this_frame: bool,
}

#[derive(Component)]
struct GrenadePreviewArcSegment {
    index: usize,
    mat_handle: Handle<StandardMaterial>,
}

#[derive(Component)]
struct GrenadePreviewAoERing {
    mat_handle: Handle<StandardMaterial>,
    built_radius: f32,
}

#[derive(Component)]
struct GrenadePreviewAoEDisc {
    mat_handle: Handle<StandardMaterial>,
    built_radius: f32,
}

#[derive(Component)]
struct GrenadePreviewCenterDot {
    mat_handle: Handle<StandardMaterial>,
}

fn build_flat_annulus_mesh(inner_radius: f32, outer_radius: f32, segments: usize) -> Mesh {
    let segs = segments.max(12);
    let inner = inner_radius.max(0.02);
    let outer = outer_radius.max(inner + 0.02);
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(segs * 2);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(segs * 2);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(segs * 2);
    let mut indices: Vec<u32> = Vec::with_capacity(segs * 6);

    for i in 0..segs {
        let angle = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (s, c) = angle.sin_cos();
        positions.push([c * inner, 0.0, s * inner]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([i as f32 / segs as f32, 0.0]);

        positions.push([c * outer, 0.0, s * outer]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([i as f32 / segs as f32, 1.0]);
    }

    for i in 0..segs {
        let next = (i + 1) % segs;
        let i0 = (i * 2) as u32;
        let i1 = i0 + 1;
        let n0 = (next * 2) as u32;
        let n1 = n0 + 1;
        indices.extend_from_slice(&[i0, n0, n1, i0, n1, i1]);
    }

    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(bevy::mesh::Indices::U32(indices));
    mesh
}

#[derive(SystemParam)]
struct GrenadePreviewInputParams<'w, 's> {
    match_flow: Res<'w, ClientMatchFlow>,
    match_result: Res<'w, LatestMatchResult>,
    spectator: Res<'w, ClientSpectatorState>,
    pause_state: Res<'w, LatestPauseState>,
    chat_state: Res<'w, ChatUiState>,
    shop_ui: Res<'w, ShopUiState>,
    settings_ui: Res<'w, SettingsUiState>,
    camera_control: Res<'w, CameraControlState>,
    demo_session: Res<'w, demo_client::ActiveDemoSession>,
    render_state: Res<'w, ClientRenderState>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    hero_hud_rel_q: Query<'w, 's, &'static RelativeCursorPosition, With<HeroHudRoot>>,
    keyboard: Res<'w, ButtonInput<KeyCode>>,
    mouse_button: Res<'w, ButtonInput<MouseButton>>,
    audio_q: ResMut<'w, AudioEventQueue>,
    teleport_preview: ResMut<'w, TeleportPreviewState>,
}

fn grenade_preview_input_system(
    mut grenade_preview: ResMut<GrenadePreviewState>,
    mut p: GrenadePreviewInputParams,
) {
    grenade_preview.confirm_throw_this_frame = false;

    let can_use_grenade = p.match_flow.is_in_game()
        && p.match_result.0.is_none()
        && !p.spectator.is_spectator
        && p.pause_state.0.phase == PausePhase::Running
        && !p.chat_state.is_open
        && !p.shop_ui.is_open
        && !p.settings_ui.is_open
        && !p.render_state.is_dead
        && !p.render_state.traversal_active
        && p.render_state.current_locomotion != "swimming";

    if !can_use_grenade || p.hero_hud.0.grenade_charges == 0 || p.teleport_preview.active {
        if p.keyboard.just_pressed(KeyCode::KeyF)
            && can_use_grenade
            && p.hero_hud.0.grenade_charges == 0
        {
            p.audio_q.0.push(ClientAudioEvent::EmptyGrenadeClick);
        }
        grenade_preview.active = false;
        return;
    }

    // دکمه F فقط حالت پیش‌نمایش را فعال/غیرفعال می‌کند و نارنجک را پرتاب نمی‌کند
    if p.keyboard.just_pressed(KeyCode::KeyF) {
        grenade_preview.active = !grenade_preview.active;
        if grenade_preview.active {
            p.teleport_preview.active = false;
        }
        return;
    }

    if !grenade_preview.active {
        return;
    }

    if p.keyboard.just_pressed(KeyCode::Escape)
        || p.mouse_button.just_pressed(MouseButton::Right)
    {
        grenade_preview.active = false;
        grenade_preview.suppress_right_click_this_frame = true;
        return;
    }

    let over_hero_hud = p.hero_hud_rel_q.single().is_ok_and(|rel| {
        rel.normalized
            .is_some_and(|pt| (-0.5..=0.5).contains(&pt.x) && (-0.5..=0.5).contains(&pt.y))
    });
    let ui_blocks_pointer = p.shop_ui.is_pointer_over_hud_ui
        || over_hero_hud
        || p.shop_ui.pending_sell_slot.is_some()
        || p.shop_ui.is_dragging_item
        || p.shop_ui.suppress_world_click_this_frame
        || p.camera_control.is_pointer_over_minimap
        || p.camera_control.is_dragging_minimap
        || p.demo_session.is_pointer_over_panel;
    let alt_held = p.keyboard.pressed(KeyCode::AltLeft) || p.keyboard.pressed(KeyCode::AltRight);

    // با کلیک چپ در حالت پیش‌نمایش، به جای شلیک اسلحه، نارنجک پرتاب می‌شود
    if !alt_held
        && !ui_blocks_pointer
        && !grenade_preview.wait_left_release_after_confirm
        && p.mouse_button.just_pressed(MouseButton::Left)
    {
        grenade_preview.confirm_throw_this_frame = true;
        grenade_preview.suppress_fire_this_frame = true;
        grenade_preview.wait_left_release_after_confirm = true;
        grenade_preview.active = false;
    }
}

#[derive(SystemParam)]
struct GrenadePreviewVisualParams<'w, 's> {
    config: Res<'w, GameConfig>,
    physics_world: Res<'w, CustomPhysicsWorld>,
    render_state: Res<'w, ClientRenderState>,
    hero_hud: Res<'w, LatestHeroSnapshot>,
    grenade_preview: Res<'w, GrenadePreviewState>,
    window_q: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera_q: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MobaCamera>>,
    map_obj_q: Query<'w, 's, &'static MapObjectId>,
    arc_q: Query<
        'w,
        's,
        (Entity, &'static GrenadePreviewArcSegment, &'static mut Transform),
        (
            Without<GrenadePreviewAoERing>,
            Without<GrenadePreviewAoEDisc>,
            Without<GrenadePreviewCenterDot>,
        ),
    >,
    ring_q: Query<
        'w,
        's,
        (Entity, &'static mut GrenadePreviewAoERing, &'static mut Mesh3d, &'static mut Transform),
        (
            Without<GrenadePreviewArcSegment>,
            Without<GrenadePreviewAoEDisc>,
            Without<GrenadePreviewCenterDot>,
        ),
    >,
    disc_q: Query<
        'w,
        's,
        (Entity, &'static mut GrenadePreviewAoEDisc, &'static mut Mesh3d, &'static mut Transform),
        (
            Without<GrenadePreviewArcSegment>,
            Without<GrenadePreviewAoERing>,
            Without<GrenadePreviewCenterDot>,
        ),
    >,
    dot_q: Query<
        'w,
        's,
        (Entity, &'static GrenadePreviewCenterDot, &'static mut Transform),
        (
            Without<GrenadePreviewArcSegment>,
            Without<GrenadePreviewAoERing>,
            Without<GrenadePreviewAoEDisc>,
        ),
    >,
}

fn grenade_preview_visual_system(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut p: GrenadePreviewVisualParams,
) {
    if !p.grenade_preview.active {
        for (ent, _, _) in &p.arc_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _, _) in &p.ring_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _, _) in &p.disc_q {
            safe_despawn(&mut commands, ent);
        }
        for (ent, _, _) in &p.dot_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let Ok(window) = p.window_q.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok((camera, cam_tf)) = p.camera_q.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_tf, cursor) else {
        return;
    };

    let soldier_pos = p.render_state.soldier_pos;
    let hero_in_pit = is_point_in_roshan_pit_circle(
        &p.config.map.roshan_pit,
        soldier_pos.x,
        soldier_pos.z,
        p.config.map.roshan_pit.outer_radius,
    );
    let pit_wall_prefix = format!("{}_wall_", p.config.map.roshan_pit.id);

    let resolved = moba_shared::resolve_grenade_landing_point(
        &p.config,
        &p.physics_world,
        soldier_pos,
        ray.origin,
        *ray.direction,
        true,
        p.render_state.aim_world_dir,
        |ent| {
            if let Ok(obj) = p.map_obj_q.get(ent) {
                if hero_in_pit && obj.0.starts_with(&pit_wall_prefix) {
                    return false;
                }
            }
            true
        },
    );

    let spawn_pos =
        moba_shared::compute_grenade_spawn_pos(&p.config, soldier_pos, resolved.landing_pos);
    let solution =
        moba_shared::compute_grenade_ballistic_solution(&p.config, spawn_pos, resolved.landing_pos);
    let arc_points = moba_shared::sample_grenade_arc_points(&p.config, spawn_pos, &solution);

    let gt = &p.config.combat.grenade_targeting;
    let rgb = if resolved.in_range {
        gt.preview_in_range_color_rgb
    } else {
        gt.preview_clamped_color_rgb
    };
    let line_color = Color::srgba(rgb.0, rgb.1, rgb.2, gt.preview_line_alpha);
    let disc_color = Color::srgba(rgb.0, rgb.1, rgb.2, gt.preview_disc_alpha);
    let emissive = LinearRgba::rgb(
        rgb.0 * gt.preview_emissive_intensity,
        rgb.1 * gt.preview_emissive_intensity,
        rgb.2 * gt.preview_emissive_intensity,
    );

    // ۱. رندر خط قوسی از هیرو تا نقطه فرود
    let seg_count = arc_points.len().saturating_sub(1);
    if p.arc_q.iter().count() != seg_count {
        for (ent, _, _) in &p.arc_q {
            safe_despawn(&mut commands, ent);
        }
        let seg_mesh = meshes.add(Cylinder::new(gt.preview_arc_tube_radius, 1.0));
        for i in 0..seg_count {
            let a = arc_points[i];
            let b = arc_points[i + 1];
            let delta = b - a;
            let len = delta.length().max(1e-4);
            let mid = (a + b) * 0.5;
            let rot = Quat::from_rotation_arc(Vec3::Y, delta / len);
            let mat_handle = materials.add(StandardMaterial {
                base_color: line_color,
                emissive,
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            });
            commands.spawn((
                GrenadePreviewArcSegment {
                    index: i,
                    mat_handle: mat_handle.clone(),
                },
                Mesh3d(seg_mesh.clone()),
                MeshMaterial3d(mat_handle),
                Transform::from_translation(mid)
                    .with_rotation(rot)
                    .with_scale(Vec3::new(1.0, len, 1.0)),
                NotShadowCaster,
            ));
        }
    } else {
        for (_, seg, mut tf) in &mut p.arc_q {
            if seg.index < seg_count {
                let a = arc_points[seg.index];
                let b = arc_points[seg.index + 1];
                let delta = b - a;
                let len = delta.length().max(1e-4);
                tf.translation = (a + b) * 0.5;
                tf.rotation = Quat::from_rotation_arc(Vec3::Y, delta / len);
                tf.scale = Vec3::new(1.0, len, 1.0);
                if let Some(mut mat) = materials.get_mut(&seg.mat_handle) {
                    mat.base_color = line_color;
                    mat.emissive = emissive;
                }
            }
        }
    }

    // ۲. حلقه بیرونی و دیسک شفاف شعاع انفجار (AoE) دقیقاً روی سطح نقطه فرود
    let aoe_radius = p.hero_hud.0.grenade_aoe_radius.max(0.25);
    let ring_pos = resolved.landing_pos + Vec3::Y * gt.preview_ring_surface_offset;
    let disc_pos = resolved.landing_pos + Vec3::Y * (gt.preview_ring_surface_offset * 0.5);

    if let Some((_, mut ring, mut mesh3d, mut tf)) = p.ring_q.iter_mut().next() {
        tf.translation = ring_pos;
        if (ring.built_radius - aoe_radius).abs() > 0.02 {
            let inner = (aoe_radius - gt.preview_ring_thickness).max(0.05);
            mesh3d.0 = meshes.add(build_flat_annulus_mesh(
                inner,
                aoe_radius,
                gt.preview_ring_segments,
            ));
            ring.built_radius = aoe_radius;
        }
        if let Some(mut mat) = materials.get_mut(&ring.mat_handle) {
            mat.base_color = line_color;
            mat.emissive = emissive;
        }
    } else {
        let inner = (aoe_radius - gt.preview_ring_thickness).max(0.05);
        let ring_mesh = meshes.add(build_flat_annulus_mesh(
            inner,
            aoe_radius,
            gt.preview_ring_segments,
        ));
        let mat_handle = materials.add(StandardMaterial {
            base_color: line_color,
            emissive,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            GrenadePreviewAoERing {
                mat_handle: mat_handle.clone(),
                built_radius: aoe_radius,
            },
            Mesh3d(ring_mesh),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(ring_pos),
            NotShadowCaster,
        ));
    }

    if let Some((_, mut disc, mut mesh3d, mut tf)) = p.disc_q.iter_mut().next() {
        tf.translation = disc_pos;
        if (disc.built_radius - aoe_radius).abs() > 0.02 {
            mesh3d.0 = meshes.add(Circle::new(aoe_radius));
            disc.built_radius = aoe_radius;
        }
        if let Some(mut mat) = materials.get_mut(&disc.mat_handle) {
            mat.base_color = disc_color;
            mat.emissive = LinearRgba::rgb(
                rgb.0 * gt.preview_emissive_intensity * 0.35,
                rgb.1 * gt.preview_emissive_intensity * 0.35,
                rgb.2 * gt.preview_emissive_intensity * 0.35,
            );
        }
    } else {
        let disc_mesh = meshes.add(Circle::new(aoe_radius));
        let mat_handle = materials.add(StandardMaterial {
            base_color: disc_color,
            emissive: LinearRgba::rgb(
                rgb.0 * gt.preview_emissive_intensity * 0.35,
                rgb.1 * gt.preview_emissive_intensity * 0.35,
                rgb.2 * gt.preview_emissive_intensity * 0.35,
            ),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            GrenadePreviewAoEDisc {
                mat_handle: mat_handle.clone(),
                built_radius: aoe_radius,
            },
            Mesh3d(disc_mesh),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(disc_pos)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            NotShadowCaster,
        ));
    }

    // ۳. نقطه مرکز فرود دقیق
    let dot_pos = resolved.landing_pos + Vec3::Y * (gt.preview_ring_surface_offset * 1.15);
    if let Some((_, dot, mut tf)) = p.dot_q.iter_mut().next() {
        tf.translation = dot_pos;
        if let Some(mut mat) = materials.get_mut(&dot.mat_handle) {
            mat.base_color = line_color;
            mat.emissive = emissive;
        }
    } else {
        let dot_mesh = meshes.add(Sphere::new((gt.preview_arc_tube_radius * 2.4).max(0.08)));
        let mat_handle = materials.add(StandardMaterial {
            base_color: line_color,
            emissive,
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        commands.spawn((
            GrenadePreviewCenterDot {
                mat_handle: mat_handle.clone(),
            },
            Mesh3d(dot_mesh),
            MeshMaterial3d(mat_handle),
            Transform::from_translation(dot_pos),
            NotShadowCaster,
        ));
    }
}

// =============================================================================
// سیستم استاندارد پخش ویدیوی اینترو + لود کامل Assets و Prewarm تکه‌تکه شیدرها در پس‌زمینه
// - ویدیوی MP4 (H.264) روی ترد جداگانه با openh264 + mp4 دیکود و استریم می‌شود (رم ثابت، بدون DLL خارجی)
// - صدای ویدیو همزمان با AudioPlayer داخلی Bevy پخش می‌شود
// - تمام مدل‌های GLB، تکسچرها و شیدرهای WESL در پس‌زمینه روی RAM قفل (Pin) می‌شوند
// - کامپایل شیدرهای GPU به صورت تکه‌تکه (boot_prewarm_shaders_per_frame در هر فریم) انجام می‌شود
//   تا ویدیو کاملاً روان پخش شود و هیچ مکثی (Stutter) ایجاد نشود.
// =============================================================================

#[derive(Resource, Clone, Copy)]
struct BootTargetState(AppScreenState);

/// نگهداری Handleهای قوی (Strong Handles) در طول عمر کامل برنامه تا Bevy هرگز آن‌ها را از RAM تخلیه نکند
#[derive(Resource, Default)]
struct GlobalPreloadedAssets {
    pinned_handles: Vec<bevy::asset::UntypedHandle>,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum BootIntroPhase {
    #[default]
    PlayingVideo,
    FadingToBlack,
    LoadingAssets,
}

struct DecodedIntroFrame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    pts_secs: f64,
}

#[derive(Resource, Default)]
struct BootLoadingState {
    phase: BootIntroPhase,
    elapsed_secs: f32,
    loading_elapsed_secs: f32,
    video_elapsed_secs: f64,
    first_frame_shown: bool,
    video_finished: bool,
    intro_audio_handle: Option<Handle<AudioSource>>,
    audio_ready: bool,
    audio_started: bool,
    assets_kickstarted: bool,
    assets_done: bool,
    prewarm_queue_initialized: bool,
    pending_prewarm_sources: Vec<moba_shared::BulletVfxSource>,
    total_prewarm_items: usize,
    pending_graviton_idx: usize,
    prewarm_done: bool,
    fade_out_elapsed: f32,
    video_image_handle: Option<Handle<Image>>,
    frame_rx: Option<std::sync::Mutex<std::sync::mpsc::Receiver<DecodedIntroFrame>>>,
    recycle_tx: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    pending_frame: Option<DecodedIntroFrame>,
    stop_flag: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

#[derive(Component, Clone)]
struct BootLoadingEntity;

#[derive(Component)]
struct BootLoadingCamera;

#[derive(Component)]
struct BootPrewarmDummy {
    frames_left: u32,
}

#[derive(Component)]
struct IntroVideoImageNode;

#[derive(Component)]
struct IntroAudioEntity;

#[derive(Component)]
struct IntroCornerHintText;

#[derive(Component)]
struct IntroLoadingWidget;

#[derive(Component)]
struct IntroLoadingBarFill;

#[derive(Component)]
struct IntroLoadingDot;

#[derive(Component)]
struct IntroFadeOverlay;

fn spawn_mp4_decoder_thread(
    video_path: std::path::PathBuf,
    stop_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    recycle_rx: std::sync::mpsc::Receiver<Vec<u8>>,
) -> std::sync::mpsc::Receiver<DecodedIntroFrame> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<DecodedIntroFrame>(12);
    std::thread::spawn(move || {
        use openh264::formats::YUVSource;
        use std::io::BufReader;

        let file = match std::fs::File::open(&video_path) {
            Ok(f) => f,
            Err(e) => {
                warn!("فایل ویدیوی اینترو '{}' باز نشد: {}", video_path.display(), e);
                return;
            }
        };
        let size = match file.metadata() {
            Ok(m) => m.len(),
            Err(_) => return,
        };
        let mut reader = match mp4::Mp4Reader::read_header(BufReader::new(file), size) {
            Ok(r) => r,
            Err(e) => {
                warn!("خواندن هدر MP4 '{}' شکست خورد: {}", video_path.display(), e);
                return;
            }
        };

        let mut video_track_info: Option<(u32, u32, u32, Vec<u8>, Vec<u8>)> = None;
        for track in reader.tracks().values() {
            if matches!(track.track_type(), Ok(mp4::TrackType::Video)) {
                let tid = track.track_id();
                let timescale = track.timescale().max(1);
                let sample_count = track.sample_count();
                let sps = track.sequence_parameter_set().map(|s| s.to_vec()).unwrap_or_default();
                let pps = track.picture_parameter_set().map(|p| p.to_vec()).unwrap_or_default();
                video_track_info = Some((tid, timescale, sample_count, sps, pps));
                break;
            }
        }
        let Some((track_id, timescale, sample_count, sps, pps)) = video_track_info else {
            warn!("هیچ ترک ویدیویی در فایل '{}' یافت نشد.", video_path.display());
            return;
        };

        let mut decoder = match openh264::decoder::Decoder::new() {
            Ok(d) => d,
            Err(e) => {
                warn!("راه‌اندازی دیکودر OpenH264 شکست خورد: {:?}", e);
                return;
            }
        };

        let mut nal_buf = Vec::with_capacity(256 * 1024);
        if !sps.is_empty() {
            nal_buf.clear();
            nal_buf.extend_from_slice(&[0, 0, 0, 1]);
            nal_buf.extend_from_slice(&sps);
            let _ = decoder.decode(&nal_buf);
        }
        if !pps.is_empty() {
            nal_buf.clear();
            nal_buf.extend_from_slice(&[0, 0, 0, 1]);
            nal_buf.extend_from_slice(&pps);
            let _ = decoder.decode(&nal_buf);
        }

        let mut decoded_frames = 0u32;
        let mut decode_errors = 0u32;
        let mut last_pts_secs = 0.0f64;

        for sample_idx in 1..=sample_count {
            if stop_flag.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let Ok(Some(sample)) = reader.read_sample(track_id, sample_idx) else {
                continue;
            };
            let pts_ticks = (sample.start_time as i64) + (sample.rendering_offset as i64);
            let raw_pts_secs = (pts_ticks.max(0) as f64) / (timescale as f64);
            let pts_secs = if decoded_frames == 0 {
                raw_pts_secs
            } else {
                raw_pts_secs.max(last_pts_secs)
            };

            // ارسال تک‌تک NAL Unitها به OpenH264 (تبدیل طول ۴ بایتی AVCC به Annex-B)
            let bytes = sample.bytes.as_ref();
            let mut cursor = 0usize;
            let mut channel_closed = false;
            while cursor + 4 <= bytes.len() {
                let nal_len = u32::from_be_bytes([
                    bytes[cursor],
                    bytes[cursor + 1],
                    bytes[cursor + 2],
                    bytes[cursor + 3],
                ]) as usize;
                cursor += 4;
                if nal_len == 0 || cursor + nal_len > bytes.len() {
                    break;
                }
                nal_buf.clear();
                nal_buf.extend_from_slice(&[0, 0, 0, 1]);
                nal_buf.extend_from_slice(&bytes[cursor..cursor + nal_len]);
                cursor += nal_len;

                match decoder.decode(&nal_buf) {
                    Ok(Some(yuv)) => {
                        let (w, h) = yuv.dimensions();
                        if w == 0 || h == 0 {
                            continue;
                        }
                        let needed = w * h * 4;
                        let mut rgba = match recycle_rx.try_recv() {
                            Ok(mut buf) => {
                                if buf.len() != needed {
                                    buf.resize(needed, 0);
                                }
                                buf
                            }
                            Err(_) => vec![0u8; needed],
                        };
                        yuv.write_rgba8(&mut rgba);
                        decoded_frames += 1;
                        if decoded_frames == 1 {
                            info!(
                                "اولین فریم ویدیوی اینترو دیکود شد: {}x{} (تعداد کل سمپل‌ها: {})",
                                w, h, sample_count
                            );
                        }
                        last_pts_secs = pts_secs;
                        let frame = DecodedIntroFrame {
                            width: w as u32,
                            height: h as u32,
                            rgba,
                            pts_secs,
                        };
                        if tx.send(frame).is_err() {
                            channel_closed = true;
                            break;
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        decode_errors += 1;
                        if decode_errors == 1 {
                            warn!(
                                "خطای دیکود OpenH264 در سمپل {}: {:?} (احتمالاً ویدیو با پروفایل High یا B-frame انکود شده؛ با ffmpeg به Baseline بدون B-frame تبدیل کنید)",
                                sample_idx, e
                            );
                        }
                    }
                }
            }
            if channel_closed {
                break;
            }
        }
        info!(
            "دیکودر ویدیوی اینترو به پایان رسید: {} فریم از {} سمپل دیکود شد (خطاها: {})",
            decoded_frames, sample_count, decode_errors
        );
    });
    rx
}

fn collect_files_with_ext_recursive(
    dir: &std::path::Path,
    assets_root: &std::path::Path,
    ext_lower: &str,
    out: &mut std::collections::BTreeSet<String>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_with_ext_recursive(&p, assets_root, ext_lower, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext_lower))
        {
            if let Ok(rel) = p.strip_prefix(assets_root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if !rel_str.is_empty() {
                    out.insert(rel_str);
                }
            }
        }
    }
}

fn on_enter_boot_loading_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut preloaded: ResMut<GlobalPreloadedAssets>,
    mut boot_state: ResMut<BootLoadingState>,
) {
    preloaded.pinned_handles.clear();
    let assets_root = client_assets_dir();

    // فاز اول: هیچ مدل، شیدر یا تکسچری لود نمی‌شود؛ فقط ویدیوی اینترو و صدایش با ۱۰۰٪ توان سیستم پخش می‌شود
    let audio_rel = config.performance.intro_audio_path.trim();
    let intro_audio_handle = if !audio_rel.is_empty() && assets_root.join(audio_rel).is_file() {
        Some(asset_server.load::<AudioSource>(audio_rel.to_string()))
    } else {
        None
    };

    let placeholder_img = Image::new_fill(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    let video_img_handle = images.add(placeholder_img);

    let video_full_path = assets_root.join(&config.performance.intro_video_path);
    let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (recycle_tx, recycle_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
    let frame_rx = if video_full_path.is_file() {
        Some(std::sync::Mutex::new(spawn_mp4_decoder_thread(
            video_full_path,
            std::sync::Arc::clone(&stop_flag),
            recycle_rx,
        )))
    } else {
        warn!(
            "فایل ویدیوی اینترو '{}' یافت نشد؛ مستقیماً وارد فاز لودینگ می‌شود.",
            video_full_path.display()
        );
        None
    };

    let has_video = frame_rx.is_some();
    let audio_ready = intro_audio_handle.is_none();

    *boot_state = BootLoadingState {
        phase: if has_video {
            BootIntroPhase::PlayingVideo
        } else {
            BootIntroPhase::LoadingAssets
        },
        elapsed_secs: 0.0,
        loading_elapsed_secs: 0.0,
        video_elapsed_secs: 0.0,
        first_frame_shown: false,
        video_finished: !has_video,
        intro_audio_handle,
        audio_ready,
        audio_started: false,
        assets_kickstarted: false,
        assets_done: false,
        prewarm_queue_initialized: false,
        pending_prewarm_sources: Vec::new(),
        total_prewarm_items: 0,
        pending_graviton_idx: 0,
        prewarm_done: false,
        fade_out_elapsed: 0.0,
        video_image_handle: Some(video_img_handle.clone()),
        frame_rx,
        recycle_tx: Some(recycle_tx),
        pending_frame: None,
        stop_flag: Some(stop_flag),
    };

    // دوربین اختصاصی پس‌زمینه (برای رندر UI در فاز ۱ و Prewarm شیدرها در فاز ۲)
    // هم‌ترازسازی دقیق Msaa / Hdr / Bloom با دوربین اصلی بازی تا Pipelineهای GPU دقیقاً برای رندر اصلی کامپایل شوند
    let boot_msaa = match config.lighting.msaa_samples {
        1 => Msaa::Off,
        2 => Msaa::Sample2,
        4 => Msaa::Sample4,
        8 => Msaa::Sample8,
        other => panic!("lighting.msaa_samples نامعتبر است: {}", other),
    };
    let mut boot_cam_cmds = commands.spawn((
        BootLoadingEntity,
        BootLoadingCamera,
        Camera3d::default(),
        boot_msaa,
        Hdr,
        Camera {
            order: 20,
            clear_color: bevy::camera::ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Transform::from_xyz(0.0, 2.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    if config.lighting.bloom_enabled {
        boot_cam_cmds.insert(Bloom::NATURAL);
    }

    // صفحه تمام‌صفحه سیاه: در فاز ۱ ویدیو پخش می‌شود، در فاز ۲ فقط صفحه سیاه خالی با لودینگ ظریف پایین-راست
    commands
        .spawn((
            BootLoadingEntity,
            GlobalZIndex(400),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
        ))
        .with_children(|root| {
            root.spawn((
                IntroVideoImageNode,
                ImageNode::new(video_img_handle),
                Node {
                    display: if has_video {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));

            // لایه Fade-Out نرم برای سیاه شدن تصویر در پایان ویدیو
            root.spawn((
                IntroFadeOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
            ));

            // ناحیه گوشه پایین-راست (در فاز ۱ پیام Skip ظریف؛ در فاز ۲ نوشته + نوار لودینگ مفهومی ساده)
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(32.0),
                    bottom: Val::Px(26.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(8.0),
                    ..default()
                },
            ))
            .with_children(|corner| {
                corner.spawn((
                    IntroCornerHintText,
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.88, 0.94, 0.96, 0.85)),
                ));

                // ویجت لودینگ مفهومی ساده (فقط در فاز ۲ روی صفحه سیاه نمایش داده می‌شود)
                corner
                    .spawn((
                        IntroLoadingWidget,
                        Node {
                            display: if has_video {
                                Display::None
                            } else {
                                Display::Flex
                            },
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn((
                            IntroLoadingDot,
                            Node {
                                width: Val::Px(7.0),
                                height: Val::Px(7.0),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.35, 0.85, 0.95, 0.95)),
                        ));

                        row.spawn((
                            Node {
                                width: Val::Px(132.0),
                                height: Val::Px(3.0),
                                overflow: Overflow::clip(),
                                border_radius: BorderRadius::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                        ))
                        .with_children(|track| {
                            track.spawn((
                                IntroLoadingBarFill,
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    border_radius: BorderRadius::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.35, 0.85, 0.95, 0.95)),
                            ));
                        });
                    });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn update_boot_loading_system(
    mut commands: Commands,
    (time, config, items_config, asset_server): (
        Res<Time>,
        Res<GameConfig>,
        Res<ItemsConfig>,
        Res<AssetServer>,
    ),
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (mut preloaded, registry, target): (
        ResMut<GlobalPreloadedAssets>,
        Res<BulletVfxRegistry>,
        Res<BootTargetState>,
    ),
    mut images: ResMut<Assets<Image>>,
    mut boot_state: ResMut<BootLoadingState>,
    mut next_screen: ResMut<NextState<AppScreenState>>,
    cam_q: Query<&GlobalTransform, With<BootLoadingCamera>>,
    mut prewarm_dummy_q: Query<(Entity, &mut BootPrewarmDummy)>,
    audio_q: Query<Entity, With<IntroAudioEntity>>,
    (mut video_node_q, mut loading_widget_q, mut loading_bar_q, mut hint_q, mut fade_q, mut dot_q): (
        Query<&mut Node, With<IntroVideoImageNode>>,
        Query<&mut Node, (With<IntroLoadingWidget>, Without<IntroVideoImageNode>)>,
        Query<
            &mut Node,
            (
                With<IntroLoadingBarFill>,
                Without<IntroVideoImageNode>,
                Without<IntroLoadingWidget>,
            ),
        >,
        Query<&mut Text, With<IntroCornerHintText>>,
        Query<&mut BackgroundColor, With<IntroFadeOverlay>>,
        Query<&mut BackgroundColor, (With<IntroLoadingDot>, Without<IntroFadeOverlay>)>,
    ),
) {
    let dt = time.delta_secs();
    boot_state.elapsed_secs += dt;

    match boot_state.phase {
        BootIntroPhase::PlayingVideo => {
            // ۱. صبر بسیار کوتاه تا فایل صدای اینترو آماده شود و دقیقاً هم‌زمان با فریم اول پخش شود
            if !boot_state.audio_ready {
                let ready = match boot_state.intro_audio_handle {
                    Some(ref ah) => {
                        matches!(
                            asset_server.get_load_state(ah.id()),
                            Some(bevy::asset::LoadState::Loaded)
                                | Some(bevy::asset::LoadState::Failed(_))
                        ) || boot_state.elapsed_secs >= 2.0
                    }
                    None => true,
                };
                if ready {
                    boot_state.audio_ready = true;
                }
            }

            if !boot_state.video_finished && boot_state.audio_ready {
                if boot_state.first_frame_shown {
                    boot_state.video_elapsed_secs += dt as f64;
                }
                let recycle_tx = boot_state.recycle_tx.clone();
                let mut latest_ready: Option<DecodedIntroFrame> = None;
                let mut disconnected = false;

                if let Some(pending) = boot_state.pending_frame.take() {
                    if !boot_state.first_frame_shown
                        || pending.pts_secs <= boot_state.video_elapsed_secs
                    {
                        latest_ready = Some(pending);
                    } else {
                        boot_state.pending_frame = Some(pending);
                    }
                }

                if boot_state.pending_frame.is_none() {
                    let mut next_pending: Option<DecodedIntroFrame> = None;
                    let first_shown = boot_state.first_frame_shown;
                    let vid_elapsed = boot_state.video_elapsed_secs;
                    if let Some(ref rx_mtx) = boot_state.frame_rx {
                        if let Ok(rx) = rx_mtx.lock() {
                            loop {
                                match rx.try_recv() {
                                    Ok(frame) => {
                                        if !first_shown || frame.pts_secs <= vid_elapsed {
                                            if let Some(prev) = latest_ready.replace(frame) {
                                                if let Some(ref rtx) = recycle_tx {
                                                    let _ = rtx.try_send(prev.rgba);
                                                }
                                            }
                                            if !first_shown {
                                                break;
                                            }
                                        } else {
                                            next_pending = Some(frame);
                                            break;
                                        }
                                    }
                                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                        disconnected = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if next_pending.is_some() {
                        boot_state.pending_frame = next_pending;
                    }
                }

                if let Some(mut frame) = latest_ready {
                    if let Some(ref img_h) = boot_state.video_image_handle {
                        if let Some(mut img) = images.get_mut(img_h) {
                            if img.texture_descriptor.size.width != frame.width
                                || img.texture_descriptor.size.height != frame.height
                            {
                                *img = Image::new(
                                    Extent3d {
                                        width: frame.width,
                                        height: frame.height,
                                        depth_or_array_layers: 1,
                                    },
                                    TextureDimension::D2,
                                    frame.rgba,
                                    TextureFormat::Rgba8UnormSrgb,
                                    RenderAssetUsages::MAIN_WORLD
                                        | RenderAssetUsages::RENDER_WORLD,
                                );
                            } else if let Some(ref mut data) = img.data {
                                if data.len() == frame.rgba.len() {
                                    std::mem::swap(data, &mut frame.rgba);
                                    if let Some(ref rtx) = recycle_tx {
                                        let _ = rtx.try_send(frame.rgba);
                                    }
                                } else {
                                    *data = frame.rgba;
                                }
                            } else {
                                img.data = Some(frame.rgba);
                            }
                        }
                    }
                    if !boot_state.first_frame_shown {
                        boot_state.first_frame_shown = true;
                        boot_state.video_elapsed_secs = frame.pts_secs;
                    }
                }

                if boot_state.first_frame_shown && !boot_state.audio_started {
                    boot_state.audio_started = true;
                    if let Some(ref audio_h) = boot_state.intro_audio_handle {
                        commands.spawn((
                            BootLoadingEntity,
                            IntroAudioEntity,
                            AudioPlayer::new(audio_h.clone()),
                            PlaybackSettings::ONCE.with_volume(bevy::audio::Volume::Linear(
                                config.performance.intro_audio_volume,
                            )),
                        ));
                    }
                }

                if disconnected && boot_state.pending_frame.is_none() {
                    boot_state.video_finished = true;
                }
            }

            let can_skip = config.performance.intro_skip_enabled
                && boot_state.first_frame_shown
                && boot_state.elapsed_secs >= config.performance.intro_skip_min_elapsed_secs;

            if let Ok(mut hint) = hint_q.single_mut() {
                set_text_if_changed(
                    &mut hint,
                    if can_skip {
                        "PRESS SPACE OR CLICK TO SKIP"
                    } else {
                        ""
                    },
                );
            }

            let skip_pressed = can_skip
                && (keys.just_pressed(KeyCode::Space)
                    || keys.just_pressed(KeyCode::Escape)
                    || keys.just_pressed(KeyCode::Enter)
                    || mouse.just_pressed(MouseButton::Left));

            if boot_state.video_finished || skip_pressed {
                boot_state.phase = BootIntroPhase::FadingToBlack;
                boot_state.fade_out_elapsed = 0.0;
                if let Ok(mut hint) = hint_q.single_mut() {
                    set_text_if_changed(&mut hint, "");
                }
            }
        }

        BootIntroPhase::FadingToBlack => {
            let dur = config.performance.intro_fade_out_secs;
            boot_state.fade_out_elapsed += dt;
            let alpha = if dur > 1e-4 {
                (boot_state.fade_out_elapsed / dur).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if let Ok(mut bg) = fade_q.single_mut() {
                bg.0 = Color::srgba(0.0, 0.0, 0.0, alpha);
            }
            if alpha >= 1.0 {
                // توقف کامل دیکودر ویدیو و آزادسازی منابع آن قبل از شروع فاز لودینگ
                if let Some(ref flag) = boot_state.stop_flag {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                boot_state.frame_rx = None;
                boot_state.recycle_tx = None;
                boot_state.pending_frame = None;
                boot_state.intro_audio_handle = None;
                for ent in &audio_q {
                    safe_despawn(&mut commands, ent);
                }
                if let Ok(mut vn) = video_node_q.single_mut() {
                    vn.display = Display::None;
                }
                if let Ok(mut bg) = fade_q.single_mut() {
                    bg.0 = Color::srgba(0.0, 0.0, 0.0, 0.0);
                }
                if let Ok(mut lw) = loading_widget_q.single_mut() {
                    lw.display = Display::Flex;
                }
                boot_state.loading_elapsed_secs = 0.0;
                boot_state.phase = BootIntroPhase::LoadingAssets;
            }
        }

        BootIntroPhase::LoadingAssets => {
            boot_state.loading_elapsed_secs += dt;

            // ۱. شروع یک‌باره لود تمام شیدرها، مدل‌های GLB و تصاویر با حداکثر سرعت (چون دیگر ویدیو پخش نمی‌شود)
            if !boot_state.assets_kickstarted {
                boot_state.assets_kickstarted = true;
                let assets_root = client_assets_dir();

                let mut shader_paths = std::collections::BTreeSet::<String>::new();
                collect_files_with_ext_recursive(
                    &assets_root.join("shaders"),
                    &assets_root,
                    "wesl",
                    &mut shader_paths,
                );
                for sp in &shader_paths {
                    let h: Handle<bevy::shader::Shader> = asset_server.load(sp.clone());
                    preloaded.pinned_handles.push(h.untyped());
                }

                let mut glb_paths = std::collections::BTreeSet::<String>::new();
                collect_files_with_ext_recursive(
                    &assets_root.join("models"),
                    &assets_root,
                    "glb",
                    &mut glb_paths,
                );
                let mut try_add_glb = |path: &str| {
                    let trimmed = path.trim();
                    if !trimmed.is_empty() && assets_root.join(trimmed).is_file() {
                        glb_paths.insert(trimmed.replace('\\', "/"));
                    }
                };
                try_add_glb(&config.animations.model_path);
                try_add_glb(&config.main_menu.soldier_model_path);
                try_add_glb(&config.creeps.dawn_model_path);
                try_add_glb(&config.creeps.dusk_model_path);
                for hero in &config.heroes {
                    try_add_glb(&hero.model_path);
                    try_add_glb(&hero.weapon_models.primary.model_path);
                    try_add_glb(&hero.weapon_models.pistol.model_path);
                    try_add_glb(&hero.courier.model_path);
                }
                for ct in config.neutral_camps.creep_types.values() {
                    try_add_glb(&ct.model_path);
                }
                for mp in &glb_paths {
                    let gltf_h: Handle<Gltf> = asset_server.load(mp.clone());
                    let scene_h: Handle<WorldAsset> = asset_server.load(format!("{}#Scene0", mp));
                    preloaded.pinned_handles.push(gltf_h.untyped());
                    preloaded.pinned_handles.push(scene_h.untyped());
                }

                let mut img_paths = std::collections::BTreeSet::<String>::new();
                if !config.main_menu.background_image_path.trim().is_empty()
                    && assets_root
                        .join(&config.main_menu.background_image_path)
                        .is_file()
                {
                    img_paths.insert(config.main_menu.background_image_path.clone());
                }
                for hero in &config.heroes {
                    if !hero.portrait_path.trim().is_empty()
                        && assets_root.join(&hero.portrait_path).is_file()
                    {
                        img_paths.insert(hero.portrait_path.clone());
                    }
                }
                for item in &items_config.items {
                    let ip = item.icon_path.trim();
                    if !ip.is_empty() && assets_root.join(ip).is_file() {
                        img_paths.insert(ip.to_string());
                    }
                }
                for ip in &img_paths {
                    let img_h: Handle<Image> = asset_server.load(ip.clone());
                    preloaded.pinned_handles.push(img_h.untyped());
                }
            }

            // ۲. محاسبه درصد پیشرفت واقعی لود فایل‌ها
            let total_assets = preloaded.pinned_handles.len();
            let mut loaded_assets = 0usize;
            if !boot_state.assets_done {
                for h in &preloaded.pinned_handles {
                    if matches!(
                        asset_server.get_recursive_dependency_load_state(h.id()),
                        Some(bevy::asset::RecursiveDependencyLoadState::Loaded)
                            | Some(bevy::asset::RecursiveDependencyLoadState::Failed(_))
                    ) {
                        loaded_assets += 1;
                    }
                }
                let timed_out =
                    boot_state.loading_elapsed_secs >= config.performance.boot_preload_max_wait_secs;
                if total_assets == 0 || loaded_assets >= total_assets || timed_out {
                    boot_state.assets_done = true;
                    loaded_assets = total_assets;
                }
            } else {
                loaded_assets = total_assets;
            }

            // ۳. کامپایل شیدرهای GPU پس از اتمام لود فایل‌ها
            for (ent, mut d) in &mut prewarm_dummy_q {
                if d.frames_left == 0 {
                    safe_despawn(&mut commands, ent);
                } else {
                    d.frames_left -= 1;
                }
            }

            if boot_state.assets_done && !boot_state.prewarm_done {
                if !boot_state.prewarm_queue_initialized {
                    boot_state.prewarm_queue_initialized = true;
                    boot_state.pending_prewarm_sources = registry.entries.keys().cloned().collect();
                    boot_state.pending_graviton_idx = 0;
                    boot_state.total_prewarm_items = boot_state.pending_prewarm_sources.len()
                        + registry.graviton_charged_mats.len();
                }
                let budget = config.performance.boot_prewarm_shaders_per_frame.max(1);
                let hold_frames = config.performance.boot_shader_prewarm_frames;
                if prewarm_dummy_q.is_empty() {
                    if let Ok(cam_gtf) = cam_q.single() {
                        let pos = cam_gtf.translation() + cam_gtf.forward().as_vec3() * 3.0;
                        let tf = Transform::from_translation(pos).with_scale(Vec3::splat(0.001));
                        let mut spawned_this_frame = 0usize;

                        while spawned_this_frame < budget {
                            if let Some(src) = boot_state.pending_prewarm_sources.pop() {
                                let ent = registry.spawn_bullet_entity(
                                    &mut commands,
                                    &src,
                                    tf,
                                    BootPrewarmDummy {
                                        frames_left: hold_frames,
                                    },
                                );
                                commands.entity(ent).insert(BootLoadingEntity);
                                spawned_this_frame += 1;
                            } else if boot_state.pending_graviton_idx
                                < registry.graviton_charged_mats.len()
                            {
                                let graviton_key = BulletVfxSource::Hero {
                                    hero_id: "hero_graviton_warden".to_string(),
                                    weapon_kind: WeaponKind::RicochetRail,
                                };
                                if let Some(graviton_asset) = registry
                                    .entries
                                    .get(&graviton_key)
                                    .or_else(|| registry.entries.values().next())
                                {
                                    let mat_h = registry.graviton_charged_mats
                                        [boot_state.pending_graviton_idx]
                                        .clone();
                                    commands.spawn((
                                        BootLoadingEntity,
                                        Mesh3d(graviton_asset.mesh.clone()),
                                        MeshMaterial3d(mat_h),
                                        tf,
                                        Visibility::Visible,
                                        NotShadowCaster,
                                        BootPrewarmDummy {
                                            frames_left: hold_frames,
                                        },
                                    ));
                                }
                                boot_state.pending_graviton_idx += 1;
                                spawned_this_frame += 1;
                            } else {
                                break;
                            }
                        }
                    }
                }

                if boot_state.pending_prewarm_sources.is_empty()
                    && boot_state.pending_graviton_idx >= registry.graviton_charged_mats.len()
                    && prewarm_dummy_q.is_empty()
                {
                    boot_state.prewarm_done = true;
                }
            }

            // ۴. بروزرسانی نوشته و نوار لودینگ مفهومی گوشه پایین-راست
            let asset_frac = if total_assets > 0 {
                (loaded_assets as f32 / total_assets as f32).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let prewarm_frac = if !boot_state.assets_done {
                0.0
            } else if boot_state.prewarm_done || boot_state.total_prewarm_items == 0 {
                1.0
            } else {
                let remaining = boot_state.pending_prewarm_sources.len()
                    + registry
                        .graviton_charged_mats
                        .len()
                        .saturating_sub(boot_state.pending_graviton_idx);
                let done = boot_state.total_prewarm_items.saturating_sub(remaining);
                (done as f32 / boot_state.total_prewarm_items as f32).clamp(0.0, 1.0)
            };
            let progress_pct = ((asset_frac * 0.85 + prewarm_frac * 0.15) * 100.0).clamp(0.0, 100.0);

            if let Ok(mut bar) = loading_bar_q.single_mut() {
                bar.width = Val::Percent(progress_pct);
            }
            if let Ok(mut dot) = dot_q.single_mut() {
                let pulse = 0.35 + 0.65 * ((boot_state.loading_elapsed_secs * 5.0).sin() * 0.5 + 0.5);
                dot.0 = Color::srgba(0.35, 0.85, 0.95, pulse);
            }
            if let Ok(mut hint) = hint_q.single_mut() {
                let label = if !boot_state.assets_done {
                    format!("LOADING... {}%", progress_pct.round() as u32)
                } else {
                    format!("PREPARING SHADERS... {}%", progress_pct.round() as u32)
                };
                set_text_if_changed(&mut hint, &label);
            }

            // ۵. پس از اتمام کامل لود فایل‌ها و شیدرها، ورود مستقیم به صفحه منو
            if boot_state.assets_done && boot_state.prewarm_done {
                next_screen.set(target.0);
            }
        }
    }
}

fn on_exit_boot_loading_system(
    mut commands: Commands,
    mut boot_state: ResMut<BootLoadingState>,
    boot_q: Query<Entity, With<BootLoadingEntity>>,
) {
    if let Some(ref flag) = boot_state.stop_flag {
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    boot_state.frame_rx = None;
    boot_state.recycle_tx = None;
    boot_state.intro_audio_handle = None;
    boot_state.pending_frame = None;
    for ent in &boot_q {
        safe_despawn(&mut commands, ent);
    }
}

fn set_window_icon_system(
    config: Res<GameConfig>,
    _main_thread: bevy::ecs::system::NonSendMarker,
) {
    let icon_full_path = client_assets_dir().join(&config.window.icon_path);
    let img = image::open(&icon_full_path)
        .unwrap_or_else(|e| {
            panic!(
                "خطای بحرانی: فایل آیکون پنجره '{}' خوانده نشد: {}",
                icon_full_path.display(),
                e
            )
        })
        .into_rgba8();
    let (width, height) = img.dimensions();
    let icon = winit::window::Icon::from_rgba(img.into_raw(), width, height)
        .expect("خطای بحرانی: ساخت آیکون پنجره نامعتبر بود");

    bevy::winit::WINIT_WINDOWS.with_borrow(|winit_windows| {
        for window in winit_windows.windows.values() {
            window.set_window_icon(Some(icon.clone()));
        }
    });
}
fn sync_grenade_hit_bars_system(
    mut commands: Commands,
    time: Res<Time>,
    screen_state: Res<State<AppScreenState>>,
    config: Res<GameConfig>,
    mut trail_q: ResMut<vfx_client::GrenadeFlightTrailQueue>,
    camera_q: Query<(&Camera, &GlobalTransform), With<MobaCamera>>,
    mut grenade_q: Query<(&mut NetworkGrenadeVisual, &Transform)>,
    mut bar_q: Query<(Entity, &GrenadeHitBarUi, &mut Node, &mut Visibility)>,
    mut dash_q: Query<(&GrenadeHitDash, &mut BackgroundColor)>,
) {
    if *screen_state.get() != AppScreenState::InGame {
        for (ent, _, _, _) in &bar_q {
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    let Ok((camera, cam_gtf)) = camera_q.single() else {
        return;
    };

    let dt = time.delta_secs();
    let mut active_grenades: HashMap<u64, (Vec3, u32, u32, (f32, f32, f32), f32)> = HashMap::new();
    for (mut vis, tf) in &mut grenade_q {
        vis.trail_accum += dt;
        vis.pulse_accum += dt;
        if vis.trail_accum >= 0.025 {
            vis.trail_accum = 0.0;
            let emit_pulse = if vis.pulse_accum >= 0.22 {
                vis.pulse_accum = 0.0;
                true
            } else {
                false
            };
            trail_q.0.push((tf.translation, vis.kind, emit_pulse));
        }
        active_grenades.insert(
            vis.server_id,
            (
                tf.translation,
                vis.hits_remaining,
                vis.max_hits,
                vis.effect_rgb,
                vis.visual_scale,
            ),
        );
    }

    let r = config.physics.grenade_collider_radius;
    let mut existing_bars: HashSet<u64> = HashSet::new();

    for (ent, bar, mut node, mut vis) in &mut bar_q {
        if let Some(&(world_pos, _rem, max_hits, _rgb, v_scale)) = active_grenades.get(&bar.server_id) {
            existing_bars.insert(bar.server_id);
            let anchor = world_pos + Vec3::Y * (r * v_scale * 1.45 + 0.45);
            if let Ok(vp) = camera.world_to_viewport(cam_gtf, anchor) {
                let total_w = (max_hits as f32) * 18.0 + (max_hits.saturating_sub(1) as f32) * 3.0;
                node.left = Val::Px(vp.x - total_w * 0.5);
                node.top = Val::Px(vp.y - 10.0);
                *vis = Visibility::Visible;
            } else {
                *vis = Visibility::Hidden;
            }
        } else {
            safe_despawn(&mut commands, ent);
        }
    }

    for (dash, mut bg) in &mut dash_q {
        if let Some(&(_, hits_rem, _max_hits, rgb, _)) = active_grenades.get(&dash.server_id) {
            if dash.index < hits_rem {
                bg.0 = Color::srgb(
                    (rgb.0 * 0.85 + 0.15).min(1.0),
                    (rgb.1 * 0.85 + 0.15).min(1.0),
                    (rgb.2 * 0.85 + 0.15).min(1.0),
                );
            } else {
                bg.0 = Color::srgb(0.05, 0.05, 0.07);
            }
        }
    }

    for (&gid, &(world_pos, hits_rem, max_hits, rgb, v_scale)) in &active_grenades {
        if existing_bars.contains(&gid) || max_hits == 0 {
            continue;
        }
        let anchor = world_pos + Vec3::Y * (r * v_scale * 1.45 + 0.45);
        let (left_px, top_px, init_vis) = if let Ok(vp) = camera.world_to_viewport(cam_gtf, anchor) {
            let total_w = (max_hits as f32) * 18.0 + (max_hits.saturating_sub(1) as f32) * 3.0;
            (vp.x - total_w * 0.5, vp.y - 10.0, Visibility::Visible)
        } else {
            (0.0, 0.0, Visibility::Hidden)
        };
        let active_col = Color::srgb(
            (rgb.0 * 0.85 + 0.15).min(1.0),
            (rgb.1 * 0.85 + 0.15).min(1.0),
            (rgb.2 * 0.85 + 0.15).min(1.0),
        );
        commands
            .spawn((
                GrenadeHitBarUi { server_id: gid },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(left_px),
                    top: Val::Px(top_px),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(3.0),
                    padding: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.03, 0.05, 0.65)),
                init_vis,
                GlobalZIndex(18),
            ))
            .with_children(|parent| {
                for idx in 0..max_hits {
                    let col = if idx < hits_rem {
                        active_col
                    } else {
                        Color::srgb(0.05, 0.05, 0.07)
                    };
                    parent.spawn((
                        GrenadeHitDash {
                            server_id: gid,
                            index: idx,
                        },
                        Node {
                            width: Val::Px(18.0),
                            height: Val::Px(6.0),
                            border: UiRect::all(Val::Px(1.0)),
                            border_radius: BorderRadius::all(Val::Px(1.5)),
                            ..default()
                        },
                        BackgroundColor(col),
                        BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.9)),
                    ));
                }
            });
    }
}