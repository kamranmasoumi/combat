use bevy::audio::{SpatialListener, Volume};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use moba_shared::{BulletVfxSource, GameConfig, GrenadeKind, GrenadeZoneKind, ImpactSurface, ItemActiveAbility, ItemsConfig, KillAnnouncementKind, ShotAudioSource, WeaponKind, WeatherKind};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioCategory {
    Music,
    Ambience,
    Weapons,
    Movement,
    Units,
    Ui,
    Alerts,
}

impl AudioCategory {
    pub const ALL: [Self; 7] = [
        Self::Music,
        Self::Ambience,
        Self::Weapons,
        Self::Movement,
        Self::Units,
        Self::Ui,
        Self::Alerts,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Ambience => "Ambience",
            Self::Weapons => "Weapons & Impacts",
            Self::Movement => "Footsteps & Moves",
            Self::Units => "Creeps & Turrets",
            Self::Ui => "Shop & UI",
            Self::Alerts => "Alerts & Heartbeat",
        }
    }

    pub fn index(&self) -> usize {
        match self {
            Self::Music => 0,
            Self::Ambience => 1,
            Self::Weapons => 2,
            Self::Movement => 3,
            Self::Units => 4,
            Self::Ui => 5,
            Self::Alerts => 6,
        }
    }
}

#[derive(Resource, Clone, Debug)]
pub struct AudioSettingsState {
    pub master_volume: f32,
    pub master_muted: bool,
    pub channel_volumes: [f32; 7],
    pub channel_muted: [bool; 7],
    pub dirty: bool,
}

impl AudioSettingsState {
    pub fn from_config(cfg: &moba_shared::AudioConfig) -> Self {
        Self {
            master_volume: cfg.master_volume.clamp(0.0, 1.0),
            master_muted: false,
            channel_volumes: [
                cfg.music_volume.clamp(0.0, 1.0),
                cfg.ambience_volume.clamp(0.0, 1.0),
                cfg.weapons_volume.clamp(0.0, 1.0),
                cfg.movement_volume.clamp(0.0, 1.0),
                cfg.units_volume.clamp(0.0, 1.0),
                cfg.ui_volume.clamp(0.0, 1.0),
                cfg.alerts_volume.clamp(0.0, 1.0),
            ],
            channel_muted: [false; 7],
            dirty: true,
        }
    }

    pub fn reset_from_config(&mut self, cfg: &moba_shared::AudioConfig) {
        *self = Self::from_config(cfg);
    }

    pub fn effective_gain(&self, cat: AudioCategory, low_hp_duck: f32) -> f32 {
        if self.master_muted || self.channel_muted[cat.index()] {
            return 0.0;
        }
        let ch_v = self.channel_volumes[cat.index()].clamp(0.0, 1.0);
        // افکت بم و گنگ شدن صدای محیط و نبرد هنگام کم بودن سلامتی (ضربان قلب و هشدارها دک نمی‌شوند)
        let duck = if low_hp_duck <= 0.0001 {
            0.0
        } else {
            match cat {
                AudioCategory::Alerts | AudioCategory::Ui => 1.0,
                _ => low_hp_duck,
            }
        };
        (self.master_volume * ch_v * duck).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug)]
pub enum ClientAudioEvent {
    ShotFired {
        pos: Vec3,
        source: ShotAudioSource,
    },
    TurretShotFired {
        pos: Vec3,
    },
    BulletImpact {
        pos: Vec3,
        surface: ImpactSurface,
        vfx_source: BulletVfxSource,
    },
    GrenadeBeep {
        pos: Vec3,
    },
    GrenadeExploded {
        pos: Vec3,
        grenade_kind: GrenadeKind,
        in_water: bool,
        weapon_source: Option<BulletVfxSource>,
    },
    DartAllyHeal {
        pos: Vec3,
    },
    HarpoonTetherAttached {
        pos: Vec3,
    },
    HarpoonReelPull {
        pos: Vec3,
    },
    CreepConverted {
        pos: Vec3,
    },
    CanopyBarkHook {
        pos: Vec3,
    },
    PolarityAnchorCreated {
        pos: Vec3,
    },
    PolarityMarkApplied {
        pos: Vec3,
    },
    PolarityAttract {
        pos: Vec3,
    },
    PolarityRepel {
        pos: Vec3,
    },
    LastHitGold,
    CreepDenied,
    SoulOrbClaimed {
        pos: Vec3,
    },
    SoulOrbDenied {
        pos: Vec3,
    },
    HeroLeveledUp,
    WeaponSwitch,
    EmptyGunClick,
    EmptyGrenadeClick,
    PrimaryReload,
    PistolReload,
    GrenadeThrow,
    TraversalMove {
        anim_name: String,
    },
    WaterSubmerge {
        pos: Vec3,
    },
    SwingStart,
    SwingEnd,
    SwingLand,
    HeroDeath,
    HeroRespawn,
    KillAnnouncement {
        kind: KillAnnouncementKind,
    },
    TurretDestroyed {
        pos: Vec3,
    },
    BuildingDestroyed {
        pos: Vec3,
    },
    CourierDeath,
    CourierRespawn,
    MatchStarted,
    HeroSelected,
    TeamPing,
    GamePaused,
    UnpauseCountdownTick,
    MatchEnded {
        victory: bool,
    },
    ShopOpen,
    ShopClose,
    ShopAddCart,
    ShopBuy,
    ShopCombine,
    ShopSell,
    ShopEnter,
    ShopExit,
    InventoryFull,
    NotEnoughGold,
    TeleportLoopStart {
        slot_index: usize,
        origin_pos: Vec3,
        dest_pos: Vec3,
    },
    TeleportLoopStop {
        slot_index: usize,
    },
    TeleportCompleteOrigin {
        pos: Vec3,
    },
    TeleportCompleteDest {
        pos: Vec3,
    },
    ShadowBladeActivate {
        pos: Vec3,
    },
    ShadowBladeEnd {
        pos: Vec3,
    },
    ActiveItemActivate {
        pos: Vec3,
        ability: ItemActiveAbility,
    },
    ThunderStrike {
        delay_secs: f32,
        intensity: f32,
    },
    BossRoar {
        sound_path: String,
        volume: f32,
    },
    BossDeath {
        sound_path: String,
        volume: f32,
    },
    SimorghReincarnationStart {
        sound_path: String,
        volume: f32,
    },
    SimorghReincarnationRevive {
        sound_path: String,
        volume: f32,
    },
}

#[derive(Resource, Default)]
pub struct AudioEventQueue(pub Vec<ClientAudioEvent>);

#[derive(Clone, Debug)]
pub struct ActiveBeamAudio {
    pub id: u64,
    pub hero_id: String,
    pub start_pos: Vec3,
    pub end_pos: Vec3,
    pub hit_any: bool,
}

#[derive(Resource, Default)]
pub struct AudioFrameContext {
    pub in_game: bool,
    pub in_hero_select: bool,
    pub match_elapsed_secs: f32,
    pub listener_pos: Vec3,
    pub hero_pos: Vec3,
    pub hero_hp_ratio: f32,
    pub hero_is_dead: bool,
    pub current_locomotion: String,
    pub traversal_active: bool,
    pub swing_in_air: bool,
    pub in_water: bool,
    pub current_weather: Option<WeatherKind>,
    pub active_courier_pos: Option<Vec3>,
    pub running_creeps_nearest_pos: Option<Vec3>,
    pub running_creeps_count: usize,
    pub active_beams: Vec<ActiveBeamAudio>,
    pub sonic_debuff_remaining: f32,
    pub sonic_debuff_total: f32,
    pub active_grenade_zones: Vec<(u64, GrenadeZoneKind, Vec3, f32)>,
}

#[derive(Resource, Default)]
struct AudioAssetCache(HashMap<String, Option<Handle<AudioSource>>>);

impl AudioAssetCache {
    fn get_or_load(&mut self, path: &str, asset_server: &AssetServer) -> Option<Handle<AudioSource>> {
        if path.trim().is_empty() {
            return None;
        }
        if let Some(cached) = self.0.get(path) {
            return cached.clone();
        }
        let exists = crate::client_assets_dir().join(path).is_file();
        let handle = if exists {
            Some(asset_server.load(path.to_string()))
        } else {
            println!("هشدار صدا: فایل صوتی '{}' در پوشه assets پیدا نشد!", path);
            None
        };
        self.0.insert(path.to_string(), handle.clone());
        handle
    }
}

#[derive(Component)]
struct TaggedAudio {
    category: AudioCategory,
    base_gain: f32,
}

#[derive(Component)]
struct BackgroundMusicLoop;

#[derive(Component)]
struct HeroSelectMusicLoop;

#[derive(Component)]
struct RainAmbienceLoop;

#[derive(Component)]
struct SnowAmbienceLoop;

#[derive(Component)]
struct CourierFlyLoop;

#[derive(Component)]
struct CreepMarchLoop;

#[derive(Component)]
struct SwingAirLoop;

#[derive(Component)]
struct SwimmingLoop;

#[derive(Component)]
struct TeleportLoopAudio {
    slot_index: usize,
    origin_pos: Vec3,
    dest_pos: Vec3,
}

#[derive(Component)]
struct AmbientZoneLoop {
    zone_index: usize,
    base_volume: f32,
}

#[derive(Component)]
struct SonicTinnitusLoop;

#[derive(Component)]
struct GrenadeZoneLoopAudio {
    zone_id: u64,
    kind: GrenadeZoneKind,
}

#[derive(Component)]
struct BeamWeaponLoopAudio {
    beam_id: u64,
    hero_id: String,
    is_impact: bool,
}

#[derive(Component)]
struct LowHpVignetteEdge;

#[derive(Resource, Default)]
struct AudioRuntimeTimers {
    step_timer: f32,
    shallow_water_timer: f32,
    heartbeat_timer: f32,
    low_hp_duck_factor: f32,
    active_creep_shots_window: usize,
    active_impact_sounds_window: usize,
    creep_window_timer: f32,
    prev_locomotion: String,
    listener_spawned: bool,
    music_spawned: bool,
    hero_select_music_spawned: bool,
    courier_loop_spawned: bool,
    creep_loop_spawned: bool,
    swing_air_loop_spawned: bool,
    swim_loop_spawned: bool,
    ambient_spawned: bool,
    rain_loop_spawned: bool,
    snow_loop_spawned: bool,
    sonic_tinnitus_loop_spawned: bool,
    sonic_muted: bool,
    rain_audio_blend: f32,
    snow_audio_blend: f32,
    pending_thunder_timers: Vec<(f32, f32)>,
    polarity_attract_cooldown: f32,
    polarity_repel_cooldown: f32,
    rng_state: u64,
}

fn pick_random_sound<'a>(
    list: &'a [String],
    timers: &mut AudioRuntimeTimers,
    seed_bits: u64,
) -> Option<&'a str> {
    if list.is_empty() {
        return None;
    }
    if timers.rng_state == 0 {
        timers.rng_state = 0x9E37_79B9_7F4A_7C15_u64 ^ seed_bits.max(1);
    }
    let mut x = timers.rng_state ^ seed_bits;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    if x == 0 {
        x = 0xD1B5_4A32_D192_ED03;
    }
    timers.rng_state = x;
    Some(list[(x as usize) % list.len()].as_str())
}

pub struct MobaAudioPlugin;

impl Plugin for MobaAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AudioEventQueue>()
            .init_resource::<AudioFrameContext>()
            .init_resource::<AudioAssetCache>()
            .init_resource::<AudioRuntimeTimers>()
            .add_systems(Startup, init_audio_settings_and_vignette_system)
            .add_systems(
                OnExit(crate::pregame_ui::AppScreenState::InGame),
                cleanup_ingame_audio_on_exit_system,
            )
            .add_systems(
                Update,
                (
                    process_audio_events_system,
                    update_locomotion_and_low_hp_audio_system,
                    update_loops_and_ambient_zones_system,
                    update_beam_weapon_loops_system,
                    update_grenade_zone_loops_system,
                    sync_audio_sink_volumes_system,
                )
                    .chain(),
            );
    }
}

type InGameAudioCleanupFilter = Or<(
    Or<(
        With<AudioPlayer>,
        With<TaggedAudio>,
        With<BackgroundMusicLoop>,
        With<HeroSelectMusicLoop>,
        With<RainAmbienceLoop>,
        With<SnowAmbienceLoop>,
        With<CourierFlyLoop>,
        With<CreepMarchLoop>,
    )>,
    Or<(
        With<SwingAirLoop>,
        With<SwimmingLoop>,
        With<TeleportLoopAudio>,
        With<AmbientZoneLoop>,
        With<SonicTinnitusLoop>,
        With<GrenadeZoneLoopAudio>,
        With<BeamWeaponLoopAudio>,
        With<SpatialListener>,
    )>,
)>;

fn cleanup_ingame_audio_on_exit_system(
    mut commands: Commands,
    mut queue: ResMut<AudioEventQueue>,
    mut ctx: ResMut<AudioFrameContext>,
    mut timers: ResMut<AudioRuntimeTimers>,
    audio_q: Query<Entity, InGameAudioCleanupFilter>,
    mut vignette_q: Query<&mut BackgroundColor, With<LowHpVignetteEdge>>,
) {
    queue.0.clear();
    *ctx = AudioFrameContext::default();
    *timers = AudioRuntimeTimers::default();
    for ent in &audio_q {
        commands.entity(ent).despawn();
    }
    for mut bg in &mut vignette_q {
        bg.0 = Color::NONE;
    }
}

fn init_audio_settings_and_vignette_system(
    mut commands: Commands,
    config: Res<GameConfig>,
) {
    commands.insert_resource(AudioSettingsState::from_config(&config.audio));

    // ۴ نوار حاشیه قرمز اطراف صفحه برای افکت کم شدن سلامتی
    let edge_thick = 22.0;
    for (left, right, top, bottom, width, height) in [
        (Some(px(0.0)), Some(px(0.0)), Some(px(0.0)), None, None, Some(px(edge_thick))),
        (Some(px(0.0)), Some(px(0.0)), None, Some(px(0.0)), None, Some(px(edge_thick))),
        (Some(px(0.0)), None, Some(px(0.0)), Some(px(0.0)), Some(px(edge_thick)), None),
        (None, Some(px(0.0)), Some(px(0.0)), Some(px(0.0)), Some(px(edge_thick)), None),
    ] {
        let mut node = Node {
            position_type: PositionType::Absolute,
            ..default()
        };
        if let Some(v) = left { node.left = v; }
        if let Some(v) = right { node.right = v; }
        if let Some(v) = top { node.top = v; }
        if let Some(v) = bottom { node.bottom = v; }
        if let Some(v) = width { node.width = v; }
        if let Some(v) = height { node.height = v; }

        commands.spawn((
            LowHpVignetteEdge,
            Pickable::IGNORE,
            GlobalZIndex(135),
            node,
            BackgroundColor(Color::srgba(0.85, 0.04, 0.04, 0.0)),
        ));
    }
}

fn play_2d_sound(
    commands: &mut Commands,
    asset_server: &AssetServer,
    cache: &mut AudioAssetCache,
    settings: &AudioSettingsState,
    duck: f32,
    cat: AudioCategory,
    path: &str,
    base_gain: f32,
) {
    let eff = settings.effective_gain(cat, duck) * base_gain;
    if eff <= 0.001 {
        return;
    }
    let Some(handle) = cache.get_or_load(path, asset_server) else {
        return;
    };
    commands.spawn((
        TaggedAudio {
            category: cat,
            base_gain,
        },
        AudioPlayer::new(handle),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(eff)),
    ));
}

#[allow(clippy::too_many_arguments)]
fn play_spatial_sound(
    commands: &mut Commands,
    asset_server: &AssetServer,
    cache: &mut AudioAssetCache,
    settings: &AudioSettingsState,
    config: &GameConfig,
    listener_pos: Vec3,
    world_pos: Vec3,
    duck: f32,
    cat: AudioCategory,
    path: &str,
    base_gain: f32,
) {
    let dist = listener_pos.distance(world_pos);
    if dist > config.audio.max_hearing_distance {
        return;
    }
    let dist_atten = (1.0 - (dist / config.audio.max_hearing_distance)).clamp(0.0, 1.0);
    let gain = base_gain * dist_atten;
    let eff = settings.effective_gain(cat, duck) * gain;
    if eff <= 0.001 {
        return;
    }
    let Some(handle) = cache.get_or_load(path, asset_server) else {
        return;
    };
    commands.spawn((
        TaggedAudio {
            category: cat,
            base_gain: gain,
        },
        AudioPlayer::new(handle),
        PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(eff))
            .with_spatial(true),
        Transform::from_translation(world_pos * config.audio.spatial_scale),
    ));
}

#[allow(clippy::too_many_arguments)]
fn process_audio_events_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    items_cfg: Res<ItemsConfig>,
    asset_server: Res<AssetServer>,
    mut cache: ResMut<AudioAssetCache>,
    settings: Res<AudioSettingsState>,
    ctx: Res<AudioFrameContext>,
    mut queue: ResMut<AudioEventQueue>,
    mut timers: ResMut<AudioRuntimeTimers>,
    teleport_loops_q: Query<(Entity, &TeleportLoopAudio)>,
) {
    timers.creep_window_timer += time.delta_secs();
    if timers.creep_window_timer >= 0.25 {
        timers.creep_window_timer = 0.0;
        timers.active_creep_shots_window = 0;
        timers.active_impact_sounds_window = 0;
    }

    let dt = time.delta_secs();
    timers.polarity_attract_cooldown = (timers.polarity_attract_cooldown - dt).max(0.0);
    timers.polarity_repel_cooldown = (timers.polarity_repel_cooldown - dt).max(0.0);
    let mut thunder_idx = 0;
    while thunder_idx < timers.pending_thunder_timers.len() {
        timers.pending_thunder_timers[thunder_idx].0 -= dt;
        if timers.pending_thunder_timers[thunder_idx].0 <= 0.0 {
            let (_, intensity) = timers.pending_thunder_timers.swap_remove(thunder_idx);
            if let Some(handle) = cache.get_or_load(&config.weather.thunder_sound, &asset_server) {
                let duck = if timers.low_hp_duck_factor > 0.0 { timers.low_hp_duck_factor } else { 1.0 };
                let vol = settings.effective_gain(AudioCategory::Ambience, duck)
                    * config.weather.thunder_volume
                    * intensity.clamp(0.5, 1.5);
                commands.spawn((
                    AudioPlayer::new(handle),
                    PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol)),
                ));
            }
        } else {
            thunder_idx += 1;
        }
    }

    if queue.0.is_empty() {
        return;
    }

    let duck = if timers.sonic_muted {
        0.0
    } else if timers.low_hp_duck_factor > 0.0 {
        timers.low_hp_duck_factor
    } else {
        1.0
    };
    let a = &config.audio;

    for ev in queue.0.drain(..) {
        match ev {
            ClientAudioEvent::ShotFired { pos, source } => match source {
                ShotAudioSource::Hero { hero_id, weapon_kind } => {
                    if let Some(hw) = a.hero_weapons.get(&hero_id) {
                        let (path, base_vol) = if weapon_kind == WeaponKind::Pistol {
                            (&hw.pistol_fire_sound, hw.pistol_fire_volume)
                        } else {
                            (&hw.primary_fire_sound, hw.primary_fire_volume)
                        };
                        play_spatial_sound(
                            &mut commands,
                            &asset_server,
                            &mut cache,
                            &settings,
                            &config,
                            ctx.listener_pos,
                            pos,
                            duck,
                            AudioCategory::Weapons,
                            path,
                            base_vol,
                        );
                    }
                }
                ShotAudioSource::Creep => {
                    if timers.active_creep_shots_window < a.creep_fire_max_concurrent {
                        timers.active_creep_shots_window += 1;
                        let crowd_scale = 1.0
                            / (1.0
                                + (timers.active_creep_shots_window.saturating_sub(1) as f32)
                                    * a.creep_fire_crowd_ducking);
                        play_spatial_sound(
                            &mut commands,
                            &asset_server,
                            &mut cache,
                            &settings,
                            &config,
                            ctx.listener_pos,
                            pos,
                            duck,
                            AudioCategory::Units,
                            &a.creep_fire_sound,
                            crowd_scale * a.creep_fire_volume,
                        );
                    }
                }
            },
            ClientAudioEvent::TurretShotFired { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Units,
                    &a.turret_fire_sound,
                    a.turret_fire_volume,
                );
            }
            ClientAudioEvent::BulletImpact {
                pos,
                surface,
                vfx_source,
            } => {
                let is_hero_impact = matches!(vfx_source, BulletVfxSource::Hero { .. });
                if let BulletVfxSource::Hero {
                    hero_id,
                    weapon_kind,
                } = vfx_source
                {
                    if let Some(hw) = a.hero_weapons.get(&hero_id) {
                        let (path, base_vol) = if weapon_kind == WeaponKind::Pistol {
                            (&hw.pistol_impact_sound, hw.pistol_impact_volume)
                        } else {
                            (&hw.primary_impact_sound, hw.primary_impact_volume)
                        };
                        play_spatial_sound(
                            &mut commands,
                            &asset_server,
                            &mut cache,
                            &settings,
                            &config,
                            ctx.listener_pos,
                            pos,
                            duck,
                            AudioCategory::Weapons,
                            path,
                            base_vol,
                        );
                    }
                }
                let impact_cap = if is_hero_impact { 12 } else { 5 };
                if timers.active_impact_sounds_window < impact_cap {
                    timers.active_impact_sounds_window += 1;
                    let impact_duck = 1.0
                        / (1.0
                            + (timers.active_impact_sounds_window.saturating_sub(1) as f32)
                                * 0.18);
                    let (list, vol) = match surface {
                        ImpactSurface::StoneWall => (&a.impact_stone_wall_sounds, a.impact_stone_wall_volume),
                        ImpactSurface::Tree => (&a.impact_tree_sounds, a.impact_tree_volume),
                        ImpactSurface::Turret => (&a.impact_turret_sounds, a.impact_turret_volume),
                        ImpactSurface::Character => (&a.impact_character_sounds, a.impact_character_volume),
                        ImpactSurface::Building => (&a.impact_building_sounds, a.impact_building_volume),
                        ImpactSurface::Water => (&a.impact_water_sounds, a.impact_water_volume),
                    };
                    if let Some(path) = pick_random_sound(list, &mut timers, time.elapsed_secs_f64().to_bits()) {
                        play_spatial_sound(
                            &mut commands,
                            &asset_server,
                            &mut cache,
                            &settings,
                            &config,
                            ctx.listener_pos,
                            pos,
                            duck,
                            AudioCategory::Weapons,
                            path,
                            vol * impact_duck,
                        );
                    }
                }
            }
            ClientAudioEvent::GrenadeBeep { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.grenade_countdown_beep_sound,
                    a.grenade_countdown_beep_volume,
                );
            }
            ClientAudioEvent::GrenadeExploded {
                pos,
                grenade_kind,
                in_water,
                weapon_source,
            } => {
                if let Some(BulletVfxSource::Hero {
                    hero_id,
                    weapon_kind,
                }) = weapon_source
                {
                    if let Some(hw) = a.hero_weapons.get(&hero_id) {
                        let (path, base_vol) = if weapon_kind == WeaponKind::Pistol {
                            (&hw.pistol_impact_sound, hw.pistol_impact_volume)
                        } else {
                            (&hw.primary_impact_sound, hw.primary_impact_volume)
                        };
                        play_spatial_sound(
                            &mut commands,
                            &asset_server,
                            &mut cache,
                            &settings,
                            &config,
                            ctx.listener_pos,
                            pos,
                            duck,
                            AudioCategory::Weapons,
                            path,
                            base_vol,
                        );
                    }
                } else {
                    let (sound_path, vol) = match grenade_kind {
                        GrenadeKind::Explosive => {
                            if in_water {
                                (&a.grenade_water_explosion_sound, a.grenade_water_explosion_volume)
                            } else {
                                (&a.grenade_explosion_sound, a.grenade_explosion_volume)
                            }
                        }
                        GrenadeKind::Smoke => (&a.grenade_smoke_detonate_sound, a.grenade_smoke_detonate_volume),
                        GrenadeKind::Sonic => (&a.grenade_sonic_detonate_sound, a.grenade_sonic_detonate_volume),
                        GrenadeKind::Fire => (&a.grenade_fire_detonate_sound, a.grenade_fire_detonate_volume),
                        GrenadeKind::Slow => (&a.grenade_slow_detonate_sound, a.grenade_slow_detonate_volume),
                        GrenadeKind::StaminaDrain => (&a.grenade_stamina_drain_detonate_sound, a.grenade_stamina_drain_detonate_volume),
                        GrenadeKind::Disarm => (&a.grenade_disarm_detonate_sound, a.grenade_disarm_detonate_volume),
                        GrenadeKind::Vision => (&a.grenade_vision_detonate_sound, a.grenade_vision_detonate_volume),
                        GrenadeKind::GravityVortex => (&a.grenade_vortex_detonate_sound, a.grenade_vortex_detonate_volume),
                        GrenadeKind::TectonicWall => (&a.grenade_wall_detonate_sound, a.grenade_wall_detonate_volume),
                        GrenadeKind::BioNano => (&a.grenade_bionano_detonate_sound, a.grenade_bionano_detonate_volume),
                        GrenadeKind::StasisDome => (&a.grenade_stasis_detonate_sound, a.grenade_stasis_detonate_volume),
                        GrenadeKind::LaserTripwire => (&a.grenade_disarm_detonate_sound, a.grenade_disarm_detonate_volume),
                        GrenadeKind::HoloDecoy => (&a.grenade_bionano_detonate_sound, a.grenade_bionano_detonate_volume),
                        GrenadeKind::EclipseOrb => (&a.grenade_eclipse_detonate_sound, a.grenade_eclipse_detonate_volume),
                        GrenadeKind::SeedlingPod => (&a.grenade_seedling_detonate_sound, a.grenade_seedling_detonate_volume),
                        GrenadeKind::GaussOvercharge => (&a.grenade_gauss_detonate_sound, a.grenade_gauss_detonate_volume),
                    };
                    play_spatial_sound(
                        &mut commands,
                        &asset_server,
                        &mut cache,
                        &settings,
                        &config,
                        ctx.listener_pos,
                        pos,
                        duck,
                        AudioCategory::Weapons,
                        sound_path,
                        vol,
                    );
                }
            }
            ClientAudioEvent::DartAllyHeal { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.dart_ally_heal_sound,
                    a.dart_ally_heal_volume,
                );
            }
            ClientAudioEvent::HarpoonTetherAttached { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.harpoon_tether_attach_sound,
                    a.harpoon_tether_attach_volume,
                );
            }
            ClientAudioEvent::HarpoonReelPull { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.harpoon_reel_pull_sound,
                    a.harpoon_reel_pull_volume,
                );
            }
            ClientAudioEvent::CreepConverted { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.override_creep_convert_sound,
                    a.override_creep_convert_volume,
                );
            }
            ClientAudioEvent::CanopyBarkHook { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.canopy_bark_hook_sound,
                    a.canopy_bark_hook_volume,
                );
            }
            ClientAudioEvent::PolarityAnchorCreated { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.polarity_anchor_plant_sound,
                    a.polarity_anchor_plant_volume,
                );
            }
            ClientAudioEvent::PolarityMarkApplied { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Weapons,
                    &a.polarity_mark_apply_sound,
                    a.polarity_mark_apply_volume,
                );
            }
            ClientAudioEvent::PolarityAttract { pos } => {
                if timers.polarity_attract_cooldown <= 0.0 {
                    timers.polarity_attract_cooldown = 0.38;
                    play_spatial_sound(
                        &mut commands,
                        &asset_server,
                        &mut cache,
                        &settings,
                        &config,
                        ctx.listener_pos,
                        pos,
                        duck,
                        AudioCategory::Weapons,
                        &a.polarity_attract_sound,
                        a.polarity_attract_volume,
                    );
                }
            }
            ClientAudioEvent::PolarityRepel { pos } => {
                if timers.polarity_repel_cooldown <= 0.0 {
                    timers.polarity_repel_cooldown = 0.38;
                    play_spatial_sound(
                        &mut commands,
                        &asset_server,
                        &mut cache,
                        &settings,
                        &config,
                        ctx.listener_pos,
                        pos,
                        duck,
                        AudioCategory::Weapons,
                        &a.polarity_repel_sound,
                        a.polarity_repel_volume,
                    );
                }
            }
            ClientAudioEvent::LastHitGold => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.gold_gain_sound, a.gold_gain_volume);
            }
            ClientAudioEvent::CreepDenied => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.deny_sound, a.deny_volume);
            }
            ClientAudioEvent::SoulOrbClaimed { pos } => {
                let so = &config.creeps.soul_orb;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    1.0,
                    AudioCategory::Ui,
                    &so.claim_sound,
                    so.claim_volume,
                );
            }
            ClientAudioEvent::SoulOrbDenied { pos } => {
                let so = &config.creeps.soul_orb;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    1.0,
                    AudioCategory::Ui,
                    &so.deny_sound,
                    so.deny_volume,
                );
            }
            ClientAudioEvent::HeroLeveledUp => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.level_up_sound, a.level_up_volume);
            }
            ClientAudioEvent::WeaponSwitch => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.weapon_switch_sound, a.weapon_switch_volume);
            }
            ClientAudioEvent::EmptyGunClick => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.empty_gun_click_sound, a.empty_gun_click_volume);
            }
            ClientAudioEvent::EmptyGrenadeClick => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.empty_grenade_click_sound, a.empty_grenade_click_volume);
            }
            ClientAudioEvent::PrimaryReload => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.primary_reload_sound, a.primary_reload_volume);
            }
            ClientAudioEvent::PistolReload => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.pistol_reload_sound, a.pistol_reload_volume);
            }
            ClientAudioEvent::GrenadeThrow => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Weapons, &a.grenade_throw_sound, a.grenade_throw_volume);
            }
            ClientAudioEvent::TraversalMove { anim_name } => {
                let (path, vol) = match anim_name.as_str() {
                    "run_to_dive" => (&a.run_to_dive_sound, a.run_to_dive_volume),
                    "running_slide" => (&a.running_slide_sound, a.running_slide_volume),
                    "quick_roll_to_run" => (&a.quick_roll_to_run_sound, a.quick_roll_to_run_volume),
                    "running_dive_roll" => (&a.running_dive_roll_sound, a.running_dive_roll_volume),
                    "jump_over" => (&a.jump_over_sound, a.jump_over_volume),
                    _ => (&a.obstacle_jump_sound, a.obstacle_jump_volume),
                };
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Movement, path, vol);
            }
            ClientAudioEvent::WaterSubmerge { pos } => {
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Movement,
                    &a.water_submerge_sound,
                    a.water_submerge_volume,
                );
            }
            ClientAudioEvent::SwingStart => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Movement, &a.swing_start_sound, a.swing_start_volume);
            }
            ClientAudioEvent::SwingEnd => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Movement, &a.swing_end_sound, a.swing_end_volume);
            }
            ClientAudioEvent::SwingLand => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Movement, &a.swing_land_sound, a.swing_land_volume);
            }
            ClientAudioEvent::HeroDeath => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.hero_death_sound, a.hero_death_volume);
            }
            ClientAudioEvent::HeroRespawn => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.hero_respawn_sound, a.hero_respawn_volume);
            }
            ClientAudioEvent::KillAnnouncement { kind } => {
                let tier = config.kill_announcer.tier(kind);
                play_2d_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    1.0,
                    AudioCategory::Alerts,
                    &tier.sound_path,
                    tier.sound_volume,
                );
            }
            ClientAudioEvent::TurretDestroyed { pos } => {
                play_spatial_sound(&mut commands, &asset_server, &mut cache, &settings, &config, ctx.listener_pos, pos, duck, AudioCategory::Units, &a.turret_destroy_sound, a.turret_destroy_volume);
            }
            ClientAudioEvent::BuildingDestroyed { pos } => {
                play_spatial_sound(&mut commands, &asset_server, &mut cache, &settings, &config, ctx.listener_pos, pos, duck, AudioCategory::Units, &a.building_destroy_sound, a.building_destroy_volume);
            }
            ClientAudioEvent::CourierDeath => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.courier_death_sound, a.courier_death_volume);
            }
            ClientAudioEvent::CourierRespawn => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.courier_respawn_sound, a.courier_respawn_volume);
            }
            ClientAudioEvent::MatchStarted => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.match_start_sound, a.match_start_volume);
            }
            ClientAudioEvent::HeroSelected => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.hero_select_pick_sound, a.hero_select_pick_volume);
            }
            ClientAudioEvent::TeamPing => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.team_ping_sound, a.team_ping_volume);
            }
            ClientAudioEvent::GamePaused => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.game_pause_sound, a.game_pause_volume);
            }
            ClientAudioEvent::UnpauseCountdownTick => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, &a.unpause_countdown_sound, a.unpause_countdown_volume);
            }
            ClientAudioEvent::MatchEnded { victory } => {
                let (path, vol) = if victory { (&a.victory_sound, a.victory_volume) } else { (&a.defeat_sound, a.defeat_volume) };
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Alerts, path, vol);
            }
            ClientAudioEvent::ShopOpen => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_open_sound, a.shop_open_volume);
            }
            ClientAudioEvent::ShopClose => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_close_sound, a.shop_close_volume);
            }
            ClientAudioEvent::ShopAddCart => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_add_cart_sound, a.shop_add_cart_volume);
            }
            ClientAudioEvent::ShopBuy => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_buy_sound, a.shop_buy_volume);
            }
            ClientAudioEvent::ShopCombine => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_combine_sound, a.shop_combine_volume);
            }
            ClientAudioEvent::ShopSell => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_sell_sound, a.shop_sell_volume);
            }
            ClientAudioEvent::ShopEnter => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_enter_sound, a.shop_enter_volume);
            }
            ClientAudioEvent::ShopExit => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.shop_exit_sound, a.shop_exit_volume);
            }
            ClientAudioEvent::InventoryFull => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.inventory_full_sound, a.inventory_full_volume);
            }
            ClientAudioEvent::NotEnoughGold => {
                play_2d_sound(&mut commands, &asset_server, &mut cache, &settings, duck, AudioCategory::Ui, &a.not_enough_gold_sound, a.not_enough_gold_volume);
            }
            ClientAudioEvent::TeleportLoopStart {
                slot_index,
                origin_pos,
                dest_pos,
            } => {
                for (ent, tloop) in teleport_loops_q.iter() {
                    if tloop.slot_index == slot_index {
                        commands.entity(ent).despawn();
                    }
                }
                let tp_cfg = &items_cfg.teleport;
                if let Some(handle) = cache.get_or_load(&tp_cfg.loop_sound, &asset_server) {
                    let d_orig = ctx.listener_pos.distance(origin_pos);
                    let d_dest = ctx.listener_pos.distance(dest_pos);
                    let (closest_pos, dist) = if d_orig <= d_dest {
                        (origin_pos, d_orig)
                    } else {
                        (dest_pos, d_dest)
                    };
                    let atten = if dist < a.max_hearing_distance {
                        (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let vol = settings.effective_gain(AudioCategory::Units, duck)
                        * atten
                        * tp_cfg.loop_volume;
                    commands.spawn((
                        TeleportLoopAudio {
                            slot_index,
                            origin_pos,
                            dest_pos,
                        },
                        AudioPlayer::new(handle),
                        PlaybackSettings::LOOP
                            .with_volume(Volume::Linear(vol))
                            .with_spatial(true),
                        Transform::from_translation(closest_pos * a.spatial_scale),
                    ));
                }
            }
            ClientAudioEvent::TeleportLoopStop { slot_index } => {
                for (ent, tloop) in teleport_loops_q.iter() {
                    if tloop.slot_index == slot_index {
                        commands.entity(ent).despawn();
                    }
                }
            }
            ClientAudioEvent::TeleportCompleteOrigin { pos } => {
                let tp_cfg = &items_cfg.teleport;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Units,
                    &tp_cfg.complete_origin_sound,
                    tp_cfg.complete_origin_volume,
                );
            }
            ClientAudioEvent::TeleportCompleteDest { pos } => {
                let tp_cfg = &items_cfg.teleport;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Units,
                    &tp_cfg.complete_dest_sound,
                    tp_cfg.complete_dest_volume,
                );
            }
            ClientAudioEvent::ShadowBladeActivate { pos } => {
                let sb_cfg = &items_cfg.shadow_blade;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Units,
                    &sb_cfg.activate_sound,
                    sb_cfg.activate_volume,
                );
            }
            ClientAudioEvent::ThunderStrike { delay_secs, intensity } => {
                timers.pending_thunder_timers.push((delay_secs.max(0.0), intensity));
            }
            ClientAudioEvent::BossRoar { sound_path, volume }
            | ClientAudioEvent::BossDeath { sound_path, volume }
            | ClientAudioEvent::SimorghReincarnationStart { sound_path, volume }
            | ClientAudioEvent::SimorghReincarnationRevive { sound_path, volume } => {
                play_2d_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    1.0,
                    AudioCategory::Alerts,
                    &sound_path,
                    volume,
                );
            }
            ClientAudioEvent::ShadowBladeEnd { pos } => {
                let sb_cfg = &items_cfg.shadow_blade;
                play_spatial_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    &config,
                    ctx.listener_pos,
                    pos,
                    duck,
                    AudioCategory::Units,
                    &sb_cfg.end_sound,
                    sb_cfg.end_volume,
                );
            }
            ClientAudioEvent::ActiveItemActivate { pos, ability } => {
                let sound_opt = match ability {
                    ItemActiveAbility::ReflectArmor => Some((
                        items_cfg.reflect_armor.activate_sound.as_str(),
                        items_cfg.reflect_armor.activate_volume,
                    )),
                    ItemActiveAbility::BulletImmunity => Some((
                        items_cfg.bullet_immunity.activate_sound.as_str(),
                        items_cfg.bullet_immunity.activate_volume,
                    )),
                    ItemActiveAbility::NullPulse => Some((
                        items_cfg.null_pulse.activate_sound.as_str(),
                        items_cfg.null_pulse.activate_volume,
                    )),
                    ItemActiveAbility::SonarReveal => Some((
                        items_cfg.sonar_reveal.activate_sound.as_str(),
                        items_cfg.sonar_reveal.activate_volume,
                    )),
                    ItemActiveAbility::KineticDash => Some((
                        items_cfg.kinetic_dash.activate_sound.as_str(),
                        items_cfg.kinetic_dash.activate_volume,
                    )),
                    ItemActiveAbility::ShadowBlade => Some((
                        items_cfg.shadow_blade.activate_sound.as_str(),
                        items_cfg.shadow_blade.activate_volume,
                    )),
                    ItemActiveAbility::Teleport | ItemActiveAbility::None | ItemActiveAbility::SimorghFeather => None,
                };
                if let Some((path, vol)) = sound_opt {
                    play_spatial_sound(
                        &mut commands,
                        &asset_server,
                        &mut cache,
                        &settings,
                        &config,
                        ctx.listener_pos,
                        pos,
                        duck,
                        AudioCategory::Units,
                        path,
                        vol,
                    );
                }
            }
        }
    }
}

fn update_locomotion_and_low_hp_audio_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    mut cache: ResMut<AudioAssetCache>,
    settings: Res<AudioSettingsState>,
    ctx: Res<AudioFrameContext>,
    mut timers: ResMut<AudioRuntimeTimers>,
    mut vignette_q: Query<&mut BackgroundColor, With<LowHpVignetteEdge>>,
) {
    let dt = time.delta_secs();
    let a = &config.audio;

    // ۱. محاسبه وضعیت کم بودن سلامتی (ضربان قلب + بم شدن صداهای محیط + افکت قرمز اطراف صفحه)
    let mut vignette_alpha = 0.0_f32;
    let mut target_duck = 1.0_f32;

    if ctx.in_game && !ctx.hero_is_dead && ctx.hero_hp_ratio < a.low_hp_threshold_ratio {
        let severity = ((a.low_hp_threshold_ratio - ctx.hero_hp_ratio) / a.low_hp_threshold_ratio)
            .clamp(0.0, 1.0);
        target_duck = 1.0 - severity * (1.0 - a.low_hp_world_duck_min_factor);

        let hb_interval = a.heartbeat_max_interval_secs
            - severity * (a.heartbeat_max_interval_secs - a.heartbeat_min_interval_secs);
        timers.heartbeat_timer -= dt;
        if timers.heartbeat_timer <= 0.0 {
            timers.heartbeat_timer = hb_interval.max(0.15);
            play_2d_sound(
                &mut commands,
                &asset_server,
                &mut cache,
                &settings,
                1.0,
                AudioCategory::Alerts,
                &a.heartbeat_sound,
                (0.55 + severity * 0.45) * a.heartbeat_volume,
            );
        }

        let pulse = ((time.elapsed_secs() * (3.0 + severity * 5.0)).sin() * 0.5 + 0.5) * 0.35 + 0.65;
        vignette_alpha = severity * a.low_hp_vignette_max_alpha * pulse;
    } else {
        timers.heartbeat_timer = 0.0;
    }

    let sonic_active = ctx.in_game && !ctx.hero_is_dead && ctx.sonic_debuff_remaining > 0.0;
    timers.sonic_muted = sonic_active;
    if timers.low_hp_duck_factor <= 0.0 {
        timers.low_hp_duck_factor = 1.0;
    }
    timers.low_hp_duck_factor = timers.low_hp_duck_factor + (target_duck - timers.low_hp_duck_factor) * (6.0 * dt).clamp(0.0, 1.0);

    for mut bg in &mut vignette_q {
        if sonic_active {
            let s_fade = (ctx.sonic_debuff_remaining / ctx.sonic_debuff_total.max(0.1)).clamp(0.0, 1.0);
            let sc = config.fx.grenade_explosion_vfx.sonic_color_rgb;
            let s_alpha = config.fx.grenade_explosion_vfx.sonic_vignette_max_alpha * (0.35 + 0.65 * s_fade);
            bg.0 = Color::srgba(sc.0, sc.1, sc.2, s_alpha.max(vignette_alpha));
        } else {
            bg.0 = Color::srgba(0.86, 0.05, 0.05, vignette_alpha);
        }
    }

    if !ctx.in_game || ctx.hero_is_dead {
        return;
    }

    // ۲. صدای ردپا، دویدن در آب کم‌عمق و شنا
    let loco = ctx.current_locomotion.as_str();
    let is_moving_ground = !ctx.traversal_active && (loco.starts_with("run_") || loco.starts_with("walk_"));

    if is_moving_ground && ctx.in_water {
        timers.shallow_water_timer -= dt;
        if timers.shallow_water_timer <= 0.0 {
            timers.shallow_water_timer = a.shallow_water_step_interval_secs;
            play_2d_sound(
                &mut commands,
                &asset_server,
                &mut cache,
                &settings,
                if timers.sonic_muted { 0.0 } else { timers.low_hp_duck_factor },
                AudioCategory::Movement,
                &a.shallow_water_step_sound,
                a.shallow_water_step_volume,
            );
        }
    } else if is_moving_ground {
        let rate_mult = if loco.starts_with("walk_") { 1.35 } else { 1.0 };
        timers.step_timer -= dt;
        if timers.step_timer <= 0.0 {
            timers.step_timer = a.footstep_interval_secs * rate_mult;
            let (step_list, base_vol) = match ctx.current_weather {
                Some(WeatherKind::Rainy) if !a.rain_footstep_sounds.is_empty() => {
                    (&a.rain_footstep_sounds, a.rain_footstep_volume)
                }
                Some(WeatherKind::Snowy) if !a.snow_footstep_sounds.is_empty() => {
                    (&a.snow_footstep_sounds, a.snow_footstep_volume)
                }
                _ => (&a.footstep_sounds, a.footstep_volume),
            };
            let seed_bits = time.elapsed_secs_f64().to_bits();
            if let Some(path) = pick_random_sound(step_list, &mut timers, seed_bits) {
                play_2d_sound(
                    &mut commands,
                    &asset_server,
                    &mut cache,
                    &settings,
                    if timers.sonic_muted { 0.0 } else { timers.low_hp_duck_factor },
                    AudioCategory::Movement,
                    path,
                    if loco.starts_with("walk_crouching") { base_vol * a.crouch_footstep_volume_multiplier } else { base_vol },
                );
            }
        }
    } else {
        timers.step_timer = 0.05;
        timers.shallow_water_timer = 0.05;
    }

    timers.prev_locomotion = ctx.current_locomotion.clone();
}

#[derive(SystemParam)]
struct WeatherAudioLoops<'w, 's> {
    rain_loop_q: Query<'w, 's, Option<&'static mut AudioSink>, (With<RainAmbienceLoop>, Without<AmbientZoneLoop>, Without<SwingAirLoop>, Without<SnowAmbienceLoop>, Without<TeleportLoopAudio>, Without<SwimmingLoop>, Without<HeroSelectMusicLoop>)>,
    snow_loop_q: Query<'w, 's, Option<&'static mut AudioSink>, (With<SnowAmbienceLoop>, Without<AmbientZoneLoop>, Without<SwingAirLoop>, Without<RainAmbienceLoop>, Without<TeleportLoopAudio>, Without<SwimmingLoop>, Without<HeroSelectMusicLoop>)>,
    swim_loop_q: Query<'w, 's, Option<&'static mut AudioSink>, (With<SwimmingLoop>, Without<AmbientZoneLoop>, Without<SwingAirLoop>, Without<RainAmbienceLoop>, Without<SnowAmbienceLoop>, Without<TeleportLoopAudio>, Without<HeroSelectMusicLoop>)>,
    hero_select_loop_q: Query<'w, 's, (Entity, Option<&'static mut AudioSink>), (With<HeroSelectMusicLoop>, Without<AmbientZoneLoop>, Without<SwingAirLoop>, Without<RainAmbienceLoop>, Without<SnowAmbienceLoop>, Without<TeleportLoopAudio>, Without<SwimmingLoop>)>,
    bg_music_loop_q: Query<'w, 's, Entity, With<BackgroundMusicLoop>>,
}

#[allow(clippy::too_many_arguments)]
fn update_loops_and_ambient_zones_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    items_cfg: Res<ItemsConfig>,
    asset_server: Res<AssetServer>,
    mut cache: ResMut<AudioAssetCache>,
    settings: Res<AudioSettingsState>,
    ctx: Res<AudioFrameContext>,
    time: Res<Time>,
    mut timers: ResMut<AudioRuntimeTimers>,
    mut listener_q: Query<&mut Transform, With<SpatialListener>>,
    mut courier_loop_q: Query<(&mut Transform, Option<&mut SpatialAudioSink>), (With<CourierFlyLoop>, Without<SpatialListener>, Without<CreepMarchLoop>)>,
    mut creep_loop_q: Query<(&mut Transform, Option<&mut SpatialAudioSink>), (With<CreepMarchLoop>, Without<SpatialListener>, Without<CourierFlyLoop>)>,
    mut ambient_q: Query<(&AmbientZoneLoop, Option<&mut AudioSink>), (Without<SwingAirLoop>, Without<RainAmbienceLoop>, Without<SnowAmbienceLoop>, Without<SwimmingLoop>, Without<HeroSelectMusicLoop>)>,
    mut weather_loops: WeatherAudioLoops,
    mut swing_air_q: Query<Option<&mut AudioSink>, (With<SwingAirLoop>, Without<AmbientZoneLoop>, Without<TeleportLoopAudio>, Without<SwimmingLoop>, Without<HeroSelectMusicLoop>)>,
    mut teleport_loop_q: Query<(&TeleportLoopAudio, &mut Transform, Option<&mut SpatialAudioSink>), (Without<SpatialListener>, Without<CourierFlyLoop>, Without<CreepMarchLoop>, Without<AmbientZoneLoop>, Without<SwingAirLoop>, Without<SwimmingLoop>, Without<HeroSelectMusicLoop>)>,
) {
    let a = &config.audio;
    let duck = if timers.sonic_muted {
        0.0
    } else if timers.low_hp_duck_factor > 0.0 {
        timers.low_hp_duck_factor
    } else {
        1.0
    };

    // ۱. همگام‌سازی موقعیت شنونده فضایی (SpatialListener) با دوربین/فوکوس
    let scaled_listener = ctx.listener_pos * a.spatial_scale;
    if !timers.listener_spawned {
        commands.spawn((
            SpatialListener::new(0.25),
            Transform::from_translation(scaled_listener),
        ));
        timers.listener_spawned = true;
    } else if let Ok(mut ltf) = listener_q.single_mut() {
        ltf.translation = scaled_listener;
    }

    // ۱.۵. لوپ صدای هوا هنگام تاب‌خوردن (Swing)
    if ctx.in_game && !timers.swing_air_loop_spawned {
        if let Some(handle) = cache.get_or_load(&a.swing_air_loop_sound, &asset_server) {
            commands.spawn((
                SwingAirLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
            timers.swing_air_loop_spawned = true;
        }
    }
    if let Ok(Some(mut sink)) = swing_air_q.single_mut() {
        let target_vol = if ctx.in_game && !ctx.hero_is_dead && ctx.swing_in_air {
            settings.effective_gain(AudioCategory::Movement, duck) * a.swing_air_loop_volume
        } else {
            0.0
        };
        sink.set_volume(Volume::Linear(target_vol));
    }

    // ۱.۸. لوپ موزیک پس‌زمینه فاز انتخاب هیرو (با اتمام فاز انتخاب هیرو قطع می‌شود)
    if ctx.in_hero_select && !timers.hero_select_music_spawned {
        if let Some(handle) = cache.get_or_load(&a.hero_select_music_sound, &asset_server) {
            let vol = settings.effective_gain(AudioCategory::Music, 1.0) * a.hero_select_music_volume;
            commands.spawn((
                HeroSelectMusicLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(vol)),
            ));
            timers.hero_select_music_spawned = true;
        }
    }
    for (ent, sink_opt) in &mut weather_loops.hero_select_loop_q {
        if ctx.in_hero_select {
            if let Some(mut sink) = sink_opt {
                let vol = settings.effective_gain(AudioCategory::Music, 1.0) * a.hero_select_music_volume;
                sink.set_volume(Volume::Linear(vol));
            }
        } else {
            commands.entity(ent).despawn();
            timers.hero_select_music_spawned = false;
        }
    }

    // ۲. لوپ موزیک پس‌زمینه بازی (شروع از زمان اولین موج سربازان و قطع کامل هنگام خروج به منو)
    if !ctx.in_game {
        for ent in &weather_loops.bg_music_loop_q {
            commands.entity(ent).despawn();
        }
        timers.music_spawned = false;
    } else if !timers.music_spawned && ctx.match_elapsed_secs >= config.creeps.first_wave_delay_secs {
        if let Some(handle) = cache.get_or_load(&a.background_music_sound, &asset_server) {
            let vol = settings.effective_gain(AudioCategory::Music, duck) * a.background_music_volume;
            commands.spawn((
                BackgroundMusicLoop,
                TaggedAudio {
                    category: AudioCategory::Music,
                    base_gain: a.background_music_volume,
                },
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(vol)),
            ));
            timers.music_spawned = true;
        }
    }

    // ۳. لوپ صدای پرواز Courier
    if ctx.in_game && !timers.courier_loop_spawned {
        if let Some(handle) = cache.get_or_load(&a.courier_fly_loop_sound, &asset_server) {
            commands.spawn((
                CourierFlyLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP
                    .with_volume(Volume::Linear(0.0))
                    .with_spatial(true),
                Transform::default(),
            ));
            timers.courier_loop_spawned = true;
        }
    }
    if let Ok((mut ctf, sink_opt)) = courier_loop_q.single_mut() {
        let mut target_vol = 0.0_f32;
        if let Some(c_pos) = ctx.active_courier_pos {
            ctf.translation = c_pos * a.spatial_scale;
            let dist = ctx.listener_pos.distance(c_pos);
            if dist < a.max_hearing_distance {
                let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
                target_vol = settings.effective_gain(AudioCategory::Units, duck) * atten * a.courier_fly_loop_volume;
            }
        }
        if let Some(mut sink) = sink_opt {
            sink.set_volume(Volume::Linear(target_vol));
        }
    }

    // ۴. لوپ صدای دویدن سربازان لاین (با کنترل هوشمند شلوغی و فاصله)
    if ctx.in_game && !timers.creep_loop_spawned {
        if let Some(handle) = cache.get_or_load(&a.creep_run_loop_sound, &asset_server) {
            commands.spawn((
                CreepMarchLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP
                    .with_volume(Volume::Linear(0.0))
                    .with_spatial(true),
                Transform::default(),
            ));
            timers.creep_loop_spawned = true;
        }
    }
    if let Ok((mut cr_tf, sink_opt)) = creep_loop_q.single_mut() {
        let mut target_vol = 0.0_f32;
        if let Some(near_pos) = ctx.running_creeps_nearest_pos {
            cr_tf.translation = near_pos * a.spatial_scale;
            let dist = ctx.listener_pos.distance(near_pos);
            if dist < a.max_hearing_distance {
                let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
                let count_factor = ((ctx.running_creeps_count as f32).sqrt() * 0.35).clamp(0.35, 1.0);
                target_vol = settings.effective_gain(AudioCategory::Units, duck) * atten * count_factor * a.creep_run_loop_volume;
            }
        }
        if let Some(mut sink) = sink_opt {
            sink.set_volume(Volume::Linear(target_vol));
        }
    }

    // ۵. لوپ‌های محیطی بر اساس موقعیت قاب دوربین (برکه، آبشار و هر منطقه‌ای در config.ron)
    if ctx.in_game && !timers.ambient_spawned {
        for (idx, zone) in a.ambient_zones.iter().enumerate() {
            if let Some(handle) = cache.get_or_load(&zone.sound_path, &asset_server) {
                commands.spawn((
                    AmbientZoneLoop {
                        zone_index: idx,
                        base_volume: zone.base_volume,
                    },
                    AudioPlayer::new(handle),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
                ));
            }
        }
        timers.ambient_spawned = true;
    }

    for (az, sink_opt) in &mut ambient_q {
        let Some(zone) = a.ambient_zones.get(az.zone_index) else {
            continue;
        };
        let z_pos = Vec3::new(zone.center.0, zone.center.1, zone.center.2);
        let dist = Vec2::new(ctx.listener_pos.x, ctx.listener_pos.z)
            .distance(Vec2::new(z_pos.x, z_pos.z));
        let proximity = (1.0 - (dist / zone.radius.max(1.0))).clamp(0.0, 1.0);
        let vol = if ctx.in_game {
            settings.effective_gain(AudioCategory::Ambience, duck) * az.base_volume * proximity
        } else {
            0.0
        };
        if let Some(mut sink) = sink_opt {
            sink.set_volume(Volume::Linear(vol));
        }
    }

    // ۶. لوپ صدای در حال تلپورت بر اساس فاصله قاب دوربین از مبدا یا مقصد (هر کدام نزدیک‌تر است)
    for (tloop, mut tf, sink_opt) in &mut teleport_loop_q {
        let mut target_vol = 0.0_f32;
        if ctx.in_game {
            let d_orig = ctx.listener_pos.distance(tloop.origin_pos);
            let d_dest = ctx.listener_pos.distance(tloop.dest_pos);
            let (closest_pos, dist) = if d_orig <= d_dest {
                (tloop.origin_pos, d_orig)
            } else {
                (tloop.dest_pos, d_dest)
            };
            tf.translation = closest_pos * a.spatial_scale;
            if dist < a.max_hearing_distance {
                let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
                target_vol = settings.effective_gain(AudioCategory::Units, duck)
                    * atten
                    * items_cfg.teleport.loop_volume;
            }
        }
        if let Some(mut sink) = sink_opt {
            sink.set_volume(Volume::Linear(target_vol));
        }
    }

    // ۷. لوپ صدای آب و هوا (باران و برف/سوز سرما) با Fade نرم
    let w_cfg = &config.weather;
    if ctx.in_game && !timers.rain_loop_spawned {
        if let Some(handle) = cache.get_or_load(&w_cfg.rain_loop_sound, &asset_server) {
            commands.spawn((
                RainAmbienceLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
            timers.rain_loop_spawned = true;
        }
    }
    if ctx.in_game && !timers.snow_loop_spawned {
        if let Some(handle) = cache.get_or_load(&w_cfg.snow_loop_sound, &asset_server) {
            commands.spawn((
                SnowAmbienceLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
            timers.snow_loop_spawned = true;
        }
    }
    let dt = time.delta_secs();
    let fade_step = w_cfg.audio_fade_speed * dt;
    let target_rain = if ctx.in_game && ctx.current_weather == Some(WeatherKind::Rainy) { 1.0 } else { 0.0 };
    let target_snow = if ctx.in_game && ctx.current_weather == Some(WeatherKind::Snowy) { 1.0 } else { 0.0 };
    if timers.rain_audio_blend < target_rain {
        timers.rain_audio_blend = (timers.rain_audio_blend + fade_step).min(target_rain);
    } else {
        timers.rain_audio_blend = (timers.rain_audio_blend - fade_step).max(target_rain);
    }
    if timers.snow_audio_blend < target_snow {
        timers.snow_audio_blend = (timers.snow_audio_blend + fade_step).min(target_snow);
    } else {
        timers.snow_audio_blend = (timers.snow_audio_blend - fade_step).max(target_snow);
    }
    if let Ok(Some(mut sink)) = weather_loops.rain_loop_q.single_mut() {
        let vol = settings.effective_gain(AudioCategory::Ambience, duck)
            * w_cfg.rain_loop_volume
            * timers.rain_audio_blend;
        sink.set_volume(Volume::Linear(vol));
    }
    if let Ok(Some(mut sink)) = weather_loops.snow_loop_q.single_mut() {
        let vol = settings.effective_gain(AudioCategory::Ambience, duck)
            * w_cfg.snow_loop_volume
            * timers.snow_audio_blend;
        sink.set_volume(Volume::Linear(vol));
    }

    // ۸. لوپ صدای شنا کردن هیرو در آب عمیق
    if ctx.in_game && !timers.swim_loop_spawned {
        if let Some(handle) = cache.get_or_load(&a.swim_loop_sound, &asset_server) {
            commands.spawn((
                SwimmingLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
            timers.swim_loop_spawned = true;
        }
    }
    if let Ok(Some(mut sink)) = weather_loops.swim_loop_q.single_mut() {
        let is_swimming = ctx.in_game
            && !ctx.hero_is_dead
            && !ctx.traversal_active
            && ctx.current_locomotion == "swimming";
        let target_vol = if is_swimming {
            settings.effective_gain(AudioCategory::Movement, duck) * a.swim_loop_volume
        } else {
            0.0
        };
        sink.set_volume(Volume::Linear(target_vol));
    }
}


fn sync_audio_sink_volumes_system(
    settings: Res<AudioSettingsState>,
    timers: Res<AudioRuntimeTimers>,
    mut normal_sinks: Query<(&TaggedAudio, &mut AudioSink), Without<SpatialAudioSink>>,
    mut spatial_sinks: Query<(&TaggedAudio, &mut SpatialAudioSink), Without<AudioSink>>,
) {
    let duck = if timers.sonic_muted {
        0.0
    } else if timers.low_hp_duck_factor > 0.0 {
        timers.low_hp_duck_factor
    } else {
        1.0
    };
    for (tag, mut sink) in &mut normal_sinks {
        let eff = settings.effective_gain(tag.category, duck) * tag.base_gain;
        sink.set_volume(Volume::Linear(eff));
    }
    for (tag, mut sink) in &mut spatial_sinks {
        let eff = settings.effective_gain(tag.category, duck) * tag.base_gain;
        sink.set_volume(Volume::Linear(eff));
    }
}
#[allow(clippy::too_many_arguments)]
fn update_beam_weapon_loops_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    asset_server: Res<AssetServer>,
    mut cache: ResMut<AudioAssetCache>,
    settings: Res<AudioSettingsState>,
    ctx: Res<AudioFrameContext>,
    timers: Res<AudioRuntimeTimers>,
    mut beam_loop_q: Query<(
        Entity,
        &BeamWeaponLoopAudio,
        &mut Transform,
        Option<&mut SpatialAudioSink>,
    )>,
) {
    if !ctx.in_game || ctx.active_beams.is_empty() {
        for (ent, _, _, _) in &beam_loop_q {
            commands.entity(ent).despawn();
        }
        return;
    }

    let a = &config.audio;
    let duck = if timers.sonic_muted {
        0.0
    } else if timers.low_hp_duck_factor > 0.0 {
        timers.low_hp_duck_factor
    } else {
        1.0
    };

    let mut active_fire_keys: Vec<(u64, String)> = Vec::new();
    let mut active_impact_keys: Vec<(u64, String)> = Vec::new();

    for (ent, loop_audio, mut tf, sink_opt) in &mut beam_loop_q {
        let matched = ctx
            .active_beams
            .iter()
            .find(|b| b.id == loop_audio.beam_id && b.hero_id == loop_audio.hero_id);
        let Some(beam) = matched else {
            commands.entity(ent).despawn();
            continue;
        };
        if loop_audio.is_impact && !beam.hit_any {
            commands.entity(ent).despawn();
            continue;
        }

        let world_pos = if loop_audio.is_impact {
            beam.end_pos
        } else {
            beam.start_pos
        };
        tf.translation = world_pos * a.spatial_scale;

        let mut target_vol = 0.0_f32;
        if let Some(hw) = a.hero_weapons.get(&beam.hero_id) {
            let base_vol = if loop_audio.is_impact {
                hw.primary_impact_volume
            } else {
                hw.primary_fire_volume
            };
            let dist = ctx.listener_pos.distance(world_pos);
            if dist < a.max_hearing_distance {
                let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
                target_vol = settings.effective_gain(AudioCategory::Weapons, duck) * atten * base_vol;
            }
        }
        if let Some(mut sink) = sink_opt {
            sink.set_volume(Volume::Linear(target_vol));
        }

        if loop_audio.is_impact {
            active_impact_keys.push((loop_audio.beam_id, loop_audio.hero_id.clone()));
        } else {
            active_fire_keys.push((loop_audio.beam_id, loop_audio.hero_id.clone()));
        }
    }

    for beam in &ctx.active_beams {
        let Some(hw) = a.hero_weapons.get(&beam.hero_id) else {
            continue;
        };

        if !active_fire_keys
            .iter()
            .any(|(id, hid)| *id == beam.id && hid == &beam.hero_id)
        {
            if let Some(handle) = cache.get_or_load(&hw.primary_fire_sound, &asset_server) {
                let dist = ctx.listener_pos.distance(beam.start_pos);
                let atten = if dist < a.max_hearing_distance {
                    (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let vol = settings.effective_gain(AudioCategory::Weapons, duck)
                    * atten
                    * hw.primary_fire_volume;
                commands.spawn((
                    BeamWeaponLoopAudio {
                        beam_id: beam.id,
                        hero_id: beam.hero_id.clone(),
                        is_impact: false,
                    },
                    AudioPlayer::new(handle),
                    PlaybackSettings::LOOP
                        .with_volume(Volume::Linear(vol))
                        .with_spatial(true),
                    Transform::from_translation(beam.start_pos * a.spatial_scale),
                ));
            }
        }

        if beam.hit_any
            && !active_impact_keys
                .iter()
                .any(|(id, hid)| *id == beam.id && hid == &beam.hero_id)
        {
            if let Some(handle) = cache.get_or_load(&hw.primary_impact_sound, &asset_server) {
                let dist = ctx.listener_pos.distance(beam.end_pos);
                let atten = if dist < a.max_hearing_distance {
                    (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let vol = settings.effective_gain(AudioCategory::Weapons, duck)
                    * atten
                    * hw.primary_impact_volume;
                commands.spawn((
                    BeamWeaponLoopAudio {
                        beam_id: beam.id,
                        hero_id: beam.hero_id.clone(),
                        is_impact: true,
                    },
                    AudioPlayer::new(handle),
                    PlaybackSettings::LOOP
                        .with_volume(Volume::Linear(vol))
                        .with_spatial(true),
                    Transform::from_translation(beam.end_pos * a.spatial_scale),
                ));
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn update_grenade_zone_loops_system(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    config: Res<GameConfig>,
    settings: Res<AudioSettingsState>,
    ctx: Res<AudioFrameContext>,
    mut timers: ResMut<AudioRuntimeTimers>,
    mut cache: ResMut<AudioAssetCache>,
    mut tinnitus_q: Query<Option<&mut AudioSink>, With<SonicTinnitusLoop>>,
    mut zone_loop_q: Query<
        (Entity, &GrenadeZoneLoopAudio, &mut Transform, Option<&mut SpatialAudioSink>),
        Without<SpatialListener>,
    >,
) {
    let a = &config.audio;

    if ctx.in_game && !timers.sonic_tinnitus_loop_spawned {
        if let Some(handle) = cache.get_or_load(&a.grenade_sonic_tinnitus_loop_sound, &asset_server) {
            commands.spawn((
                SonicTinnitusLoop,
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
            ));
            timers.sonic_tinnitus_loop_spawned = true;
        }
    }
    if let Ok(Some(mut sink)) = tinnitus_q.single_mut() {
        let target_vol = if ctx.in_game && !ctx.hero_is_dead && ctx.sonic_debuff_remaining > 0.0 {
            let fade = (ctx.sonic_debuff_remaining / a.grenade_sonic_tinnitus_fade_secs.max(0.05)).clamp(0.0, 1.0);
            (settings.master_volume * a.grenade_sonic_tinnitus_volume * fade).clamp(0.0, 1.0)
        } else {
            0.0
        };
        sink.set_volume(Volume::Linear(target_vol));
    }

    if !ctx.in_game {
        for (ent, _, _, _) in &zone_loop_q {
            commands.entity(ent).despawn();
        }
        return;
    }

    let duck = if timers.sonic_muted {
        0.0
    } else if timers.low_hp_duck_factor > 0.0 {
        timers.low_hp_duck_factor
    } else {
        1.0
    };

    let mut active_ids = Vec::new();
    for (ent, z_audio, mut tf, sink_opt) in &mut zone_loop_q {
        let Some(&(_, _, z_pos, _)) = ctx
            .active_grenade_zones
            .iter()
            .find(|&&(zid, zkind, _, _)| zid == z_audio.zone_id && zkind == z_audio.kind)
        else {
            commands.entity(ent).despawn();
            continue;
        };
        tf.translation = z_pos * config.audio.spatial_scale;
        if let Some(mut sink) = sink_opt {
            let base_vol = match z_audio.kind {
                GrenadeZoneKind::Smoke => a.grenade_smoke_loop_volume,
                GrenadeZoneKind::Fire => a.grenade_fire_loop_volume,
                GrenadeZoneKind::Vision => a.grenade_vision_loop_volume,
                GrenadeZoneKind::GravityVortex => a.grenade_vortex_loop_volume,
                GrenadeZoneKind::TectonicWall => a.grenade_wall_loop_volume,
                GrenadeZoneKind::BioNano => a.grenade_bionano_loop_volume,
                GrenadeZoneKind::StasisDome => a.grenade_vortex_loop_volume,
                GrenadeZoneKind::ChronoEcho => a.grenade_vortex_loop_volume * 0.45,
                GrenadeZoneKind::HarpoonTether | GrenadeZoneKind::EclipseOrb => 0.0,
                GrenadeZoneKind::LaserTripwire => a.grenade_vision_loop_volume * 0.35,
                GrenadeZoneKind::SwarmColony => a.grenade_bionano_loop_volume * 0.45,
                GrenadeZoneKind::HoloDecoy => a.grenade_vision_loop_volume * 0.40,
                GrenadeZoneKind::SeedlingTree => a.grenade_wall_loop_volume * 0.35,
                GrenadeZoneKind::PolarityAnchor => a.grenade_vortex_loop_volume * 0.40,
            };
            let dist = ctx.listener_pos.distance(z_pos);
            let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
            let vol = settings.effective_gain(AudioCategory::Weapons, duck) * atten * base_vol;
            sink.set_volume(Volume::Linear(vol));
        }
        active_ids.push((z_audio.zone_id, z_audio.kind));
    }

    for &(zid, zkind, z_pos, _) in &ctx.active_grenade_zones {
        if active_ids.contains(&(zid, zkind)) {
            continue;
        }
        let Some((path, base_vol)) = (match zkind {
            GrenadeZoneKind::Smoke => Some((&a.grenade_smoke_loop_sound, a.grenade_smoke_loop_volume)),
            GrenadeZoneKind::Fire => Some((&a.grenade_fire_loop_sound, a.grenade_fire_loop_volume)),
            GrenadeZoneKind::Vision => Some((&a.grenade_vision_loop_sound, a.grenade_vision_loop_volume)),
            GrenadeZoneKind::GravityVortex => Some((&a.grenade_vortex_loop_sound, a.grenade_vortex_loop_volume)),
            GrenadeZoneKind::TectonicWall => Some((&a.grenade_wall_loop_sound, a.grenade_wall_loop_volume)),
            GrenadeZoneKind::BioNano => Some((&a.grenade_bionano_loop_sound, a.grenade_bionano_loop_volume)),
            GrenadeZoneKind::StasisDome => Some((&a.grenade_vortex_loop_sound, a.grenade_vortex_loop_volume)),
            GrenadeZoneKind::ChronoEcho => Some((&a.grenade_vortex_loop_sound, a.grenade_vortex_loop_volume * 0.45)),
            // طناب Wire-Trapper و کره Eclipse فقط صدای تک‌شات دارند و نباید صدای لوپ پخش کنند
            GrenadeZoneKind::HarpoonTether | GrenadeZoneKind::EclipseOrb => None,
            GrenadeZoneKind::LaserTripwire => Some((&a.grenade_vision_loop_sound, a.grenade_vision_loop_volume * 0.35)),
            GrenadeZoneKind::SwarmColony => Some((&a.grenade_bionano_loop_sound, a.grenade_bionano_loop_volume * 0.45)),
            GrenadeZoneKind::HoloDecoy => Some((&a.grenade_vision_loop_sound, a.grenade_vision_loop_volume * 0.40)),
            GrenadeZoneKind::SeedlingTree => Some((&a.grenade_wall_loop_sound, a.grenade_wall_loop_volume * 0.35)),
            GrenadeZoneKind::PolarityAnchor => Some((&a.grenade_vortex_loop_sound, a.grenade_vortex_loop_volume * 0.40)),
        }) else {
            continue;
        };
        if let Some(handle) = cache.get_or_load(path, &asset_server) {
            let dist = ctx.listener_pos.distance(z_pos);
            let atten = (1.0 - dist / a.max_hearing_distance).clamp(0.0, 1.0);
            let vol = settings.effective_gain(AudioCategory::Weapons, duck) * atten * base_vol;
            commands.spawn((
                GrenadeZoneLoopAudio { zone_id: zid, kind: zkind },
                Transform::from_translation(z_pos * config.audio.spatial_scale),
                GlobalTransform::default(),
                AudioPlayer::new(handle),
                PlaybackSettings::LOOP
                    .with_spatial(true)
                    .with_volume(Volume::Linear(vol)),
            ));
        }
    }
}