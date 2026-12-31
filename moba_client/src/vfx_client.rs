use bevy::light::NotShadowCaster;
use bevy::ecs::system::SystemParam;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy_hanabi::prelude::{
    AccelModifier, Attribute, ColorOverLifetimeModifier, EffectAsset, ExprWriter, HanabiMainCamera,
    HanabiPlugin,
    LinearDragModifier, OrientMode, OrientModifier, ParticleEffect, SetAttributeModifier,
    SetPositionSphereModifier, SetVelocitySphereModifier, ShapeDimension, SizeOverLifetimeModifier,
    SpawnerSettings,
};
use moba_shared::{particle_physics_bundle, BulletVfxSource, GameConfig, GrenadeKind, ImpactSurface, WeaponKind, WeaponVfxProfile, WeatherKind};
use std::collections::{HashMap, HashSet};

// -----------------------------------------------------------------------------
// شیدرهای اختصاصی WESL: آب، تیرهای منحصر‌به‌فرد هیروها، خط تیر، شعله و موج شوک
// -----------------------------------------------------------------------------

#[derive(ShaderType, Debug, Clone)]
pub struct FogOfWarVolumeUniforms {
    /// x: map_width, y: map_height, z: unused, w: unused
    pub map_size: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FogOfWarVolumeMaterial {
    #[uniform(0)]
    pub uniforms: FogOfWarVolumeUniforms,
    #[texture(1)]
    #[sampler(2)]
    pub fog_tex: Handle<Image>,
}

impl Material for FogOfWarVolumeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/fog_of_war.wesl".into()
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
pub struct WaterUniforms {
    pub base_color: Vec4,
    pub foam_color: Vec4,
    pub flow_and_params: Vec4,
    pub camera_pos: Vec4,
    pub player_ripple: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct WaterSurfaceMaterial {
    #[uniform(0)]
    pub uniforms: WaterUniforms,
    #[texture(1)]
    #[sampler(2)]
    pub foam_tex: Handle<Image>,
}

impl Material for WaterSurfaceMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct PondWaterUniforms {
    pub deep_color: Vec4,
    pub shallow_color: Vec4,
    pub rim_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PondWaterMaterial {
    #[uniform(0)]
    pub uniforms: PondWaterUniforms,
}

impl Material for PondWaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_pond_water.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}

/// مش دیسک واحد با UV مرکزی (0.5, 0.5) برای رندر شیدر برکه واقع‌گرایانه
pub fn build_pond_disc_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let segs: usize = 64;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(segs + 1);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(segs + 1);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(segs + 1);
    let mut indices: Vec<u32> = Vec::with_capacity(segs * 3);

    positions.push([0.0, 0.0, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    uvs.push([0.5, 0.5]);

    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let c = ang.cos();
        let s = ang.sin();
        positions.push([c, 0.0, s]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([0.5 + c * 0.5, 0.5 + s * 0.5]);
    }
    for i in 0..segs {
        let next = if i + 1 == segs { 1 } else { (i + 2) as u32 };
        indices.push(0);
        indices.push(next);
        indices.push((i + 1) as u32);
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn update_pond_water_materials_time(
    time: Res<Time>,
    mut pond_mats: ResMut<Assets<PondWaterMaterial>>,
) {
    let t = time.elapsed_secs();
    for (_, mat) in pond_mats.iter_mut() {
        mat.uniforms.params.x = t;
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct BulletShaderUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VanguardBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for VanguardBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_vanguard_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FrostBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for FrostBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_frost_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct IronBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for IronBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_iron_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PyroBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for PyroBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_pyro_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VenomBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for VenomBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_venom_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ElectricBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for ElectricBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_electric_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct FlameBeamUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub camera_pos: Vec4,
    pub params: Vec4,
}

#[derive(ShaderType, Debug, Clone)]
pub struct ToxicPoolUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ToxicPoolMaterial {
    #[uniform(0)]
    pub uniforms: ToxicPoolUniforms,
}

impl Material for ToxicPoolMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_toxic_pool.wesl".into()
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
pub struct SmokeCloudUniforms {
    pub base_color: Vec4,
    pub shadow_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SmokeCloudMaterial {
    #[uniform(0)]
    pub uniforms: SmokeCloudUniforms,
}

impl Material for SmokeCloudMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_smoke_cloud.wesl".into()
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
pub struct FireZoneUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FireZoneMaterial {
    #[uniform(0)]
    pub uniforms: FireZoneUniforms,
}

impl Material for FireZoneMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_fire_zone.wesl".into()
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
pub struct SimorghReincarnationUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SimorghReincarnationMaterial {
    #[uniform(0)]
    pub uniforms: SimorghReincarnationUniforms,
}

impl Material for SimorghReincarnationMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_simorgh_reincarnation.wesl".into()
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
pub struct VisionZoneUniforms {
    pub ring_color: Vec4,
    pub fill_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VisionZoneMaterial {
    #[uniform(0)]
    pub uniforms: VisionZoneUniforms,
}

impl Material for VisionZoneMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_vision_zone.wesl".into()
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
pub struct VortexZoneUniforms {
    pub core_color: Vec4,
    pub ring_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VortexZoneMaterial {
    #[uniform(0)]
    pub uniforms: VortexZoneUniforms,
}

impl Material for VortexZoneMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_vortex_zone.wesl".into()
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
pub struct TectonicWallUniforms {
    pub stone_color: Vec4,
    pub crack_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TectonicWallMaterial {
    #[uniform(0)]
    pub uniforms: TectonicWallUniforms,
}

impl Material for TectonicWallMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_tectonic_wall.wesl".into()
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
pub struct BioNanoZoneUniforms {
    pub heal_color: Vec4,
    pub antiheal_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BioNanoZoneMaterial {
    #[uniform(0)]
    pub uniforms: BioNanoZoneUniforms,
}

impl Material for BioNanoZoneMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_bionano_zone.wesl".into()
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
pub struct StasisDomeUniforms {
    pub core_color: Vec4,
    pub rim_color: Vec4,
    // x = time_secs, y = remaining_ratio (1 -> 0), z = seed, w = glow_intensity
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct StasisDomeMaterial {
    #[uniform(0)]
    pub uniforms: StasisDomeUniforms,
}

impl Material for StasisDomeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_stasis_dome.wesl".into()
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
pub struct ChronoEchoUniforms {
    pub core_color: Vec4,
    pub accent_color: Vec4,
    // x = time_secs, y = remaining_ratio (1 -> 0), z = stacks_norm (0..1), w = glow_intensity
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ChronoEchoMaterial {
    #[uniform(0)]
    pub uniforms: ChronoEchoUniforms,
}

impl Material for ChronoEchoMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_chrono_echo.wesl".into()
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
pub struct HarpoonTetherUniforms {
    // x = time_secs, y = tension_ratio [0..1], z = hp_ratio [0..1], w = fade
    pub params: Vec4,
    pub color_a: Vec4,
    pub color_b: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct HarpoonTetherMaterial {
    #[uniform(0)]
    pub uniforms: HarpoonTetherUniforms,
}

impl Material for HarpoonTetherMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_harpoon_tether.wesl".into()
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
pub struct LaserTripwireUniforms {
    // x = time_secs, y = arming_progress [0..1], z = is_ally (1.0 / 0.0), w = fade
    pub params: Vec4,
    pub color_a: Vec4,
    pub color_b: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct LaserTripwireMaterial {
    #[uniform(0)]
    pub uniforms: LaserTripwireUniforms,
}

impl Material for LaserTripwireMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_laser_tripwire.wesl".into()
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
pub struct SwarmColonyUniforms {
    // x = time_secs, y = remaining_ratio [0..1], z = stacks_norm [0..1], w = fade
    pub params: Vec4,
    pub color_a: Vec4,
    pub color_b: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SwarmColonyMaterial {
    #[uniform(0)]
    pub uniforms: SwarmColonyUniforms,
}

impl Material for SwarmColonyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_swarm_colony.wesl".into()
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
pub struct HoloDecoyUniforms {
    // x = time_secs, y = remaining_ratio [0..1], z = is_ally (1.0 / 0.0), w = fade
    pub params: Vec4,
    pub color_a: Vec4,
    pub color_b: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct HoloDecoyMaterial {
    #[uniform(0)]
    pub uniforms: HoloDecoyUniforms,
}

impl Material for HoloDecoyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_holo_decoy.wesl".into()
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
pub struct EclipseOrbUniforms {
    /// x = time_secs, y = remaining_frac (0..1), z = radius, w = is_ally (1.0 or 0.0)
    pub params: Vec4,
    pub void_color: Vec4,
    pub corona_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct EclipseOrbMaterial {
    #[uniform(0)]
    pub uniforms: EclipseOrbUniforms,
}

impl Material for EclipseOrbMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_eclipse_orb.wesl".into()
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
pub struct SeedlingTreeUniforms {
    /// x = time_secs, y = remaining_frac (0..1), z = part (0=trunk, 1=canopy, 2=root_ring), w = is_ally
    pub params: Vec4,
    pub bark_color: Vec4,
    pub leaf_color: Vec4,
    pub sap_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SeedlingTreeMaterial {
    #[uniform(0)]
    pub uniforms: SeedlingTreeUniforms,
}

impl Material for SeedlingTreeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_seedling_tree.wesl".into()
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
pub struct CanopySplinterConeUniforms {
    /// x = progress (0..1), y = half_angle_rad, z = splinter_count, w = time_secs
    pub params: Vec4,
    pub bark_color: Vec4,
    pub sap_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CanopySplinterConeMaterial {
    #[uniform(0)]
    pub uniforms: CanopySplinterConeUniforms,
}

impl Material for CanopySplinterConeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_canopy_splinter_cone.wesl".into()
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
pub struct CanopyCamoBuffUniforms {
    /// x = time_secs, y = part (0=body leaf-veil shroud, 1=ground wind-trail ring), z = remaining_frac, w = unused
    pub params: Vec4,
    pub leaf_color: Vec4,
    pub wind_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CanopyCamoBuffMaterial {
    #[uniform(0)]
    pub uniforms: CanopyCamoBuffUniforms,
}

impl Material for CanopyCamoBuffMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_canopy_camo_buff.wesl".into()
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
pub struct CanopySplinterDebuffUniforms {
    /// x = time_secs, y = part (0=orbiting jagged thorn crown, 1=ground bramble snare ring), z = remaining_frac, w = unused
    pub params: Vec4,
    pub thorn_color: Vec4,
    pub ember_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CanopySplinterDebuffMaterial {
    #[uniform(0)]
    pub uniforms: CanopySplinterDebuffUniforms,
}

impl Material for CanopySplinterDebuffMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_canopy_splinter_debuff.wesl".into()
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
pub struct CanopyVineUniforms {
    /// x = time_secs, y = progress (0..1), z = length_m, w = unused
    pub params: Vec4,
    pub vine_color: Vec4,
    pub pulse_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CanopyVineMaterial {
    #[uniform(0)]
    pub uniforms: CanopyVineUniforms,
}

impl Material for CanopyVineMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_canopy_vine.wesl".into()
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
pub struct OverrideHackUniforms {
    /// x = time_secs, y = part (0.0 = head glitch ring, 1.0 = ground cyber ring), z = intensity, w = unused
    pub params: Vec4,
    pub primary_color: Vec4,
    pub glitch_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct OverrideHackMaterial {
    #[uniform(0)]
    pub uniforms: OverrideHackUniforms,
}

impl Material for OverrideHackMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_override_hack.wesl".into()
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
pub struct BlackoutNearsightUniforms {
    /// x = time_secs, y = part (0.0 = eye eclipse shroud, 1.0 = ground shadow ring), z = intensity, w = unused
    pub params: Vec4,
    pub void_color: Vec4,
    pub corona_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BlackoutNearsightMaterial {
    #[uniform(0)]
    pub uniforms: BlackoutNearsightUniforms,
}

impl Material for BlackoutNearsightMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blackout_nearsight.wesl".into()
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
pub struct CampBonfireUniforms {
    /// x = time_secs, y = part (0=wood logs, 1=ember bed, 2=fire flames, 3=rising smoke), z = intensity, w = unused
    pub params: Vec4,
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub smoke_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CampBonfireSolidMaterial {
    #[uniform(0)]
    pub uniforms: CampBonfireUniforms,
}

impl Material for CampBonfireSolidMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_camp_bonfire.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct CampBonfireVfxMaterial {
    #[uniform(0)]
    pub uniforms: CampBonfireUniforms,
}

impl Material for CampBonfireVfxMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_camp_bonfire.wesl".into()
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
pub struct StructureDestructionUniforms {
    /// x = time_secs, y = part (0=fireball, 1=shockwave, 2=smoke, 3=3D debris, 4=crater), z = progress (0..1), w = seed
    pub params: Vec4,
    pub core_color: Vec4,
    pub fire_color: Vec4,
    pub team_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct StructureDestructionVfxMaterial {
    #[uniform(0)]
    pub uniforms: StructureDestructionUniforms,
}

impl Material for StructureDestructionVfxMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_structure_destruction.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct StructureDebrisMaterial {
    #[uniform(0)]
    pub uniforms: StructureDestructionUniforms,
}

impl Material for StructureDebrisMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_structure_destruction.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FlameBeamMaterial {
    #[uniform(0)]
    pub uniforms: FlameBeamUniforms,
}

impl Material for FlameBeamMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_flame_beam.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FlameBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for FlameBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_flame_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BladeBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for BladeBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blade_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct GravitonBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for GravitonBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_graviton_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BoulderBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for BoulderBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_boulder_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct DartBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for DartBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_dart_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PistolBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for PistolBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_pistol_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ChronoBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for ChronoBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_chrono_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct HarpoonBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for HarpoonBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_harpoon_bullet.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SwarmBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for SwarmBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_swarm_bullet.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct EclipseBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for EclipseBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_eclipse_bullet.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SplinterBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for SplinterBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_splinter_bullet.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct FluxCoilBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for FluxCoilBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_flux_coil_bullet.wesl".into()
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

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct PolarityChargeUniforms {
    pub params: Vec4,
    pub pos_color: Vec4,
    pub neg_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PolarityChargeAuraMaterial {
    #[uniform(0)]
    pub uniforms: PolarityChargeUniforms,
}

impl Material for PolarityChargeAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_polarity_charge_aura.wesl".into()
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

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct PolarityAnchorUniforms {
    pub params: Vec4,
    pub core_color: Vec4,
    pub field_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PolarityAnchorMaterial {
    #[uniform(0)]
    pub uniforms: PolarityAnchorUniforms,
}

impl Material for PolarityAnchorMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_polarity_anchor.wesl".into()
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

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct PolarityFluxArcUniforms {
    pub params: Vec4,
    pub start_color: Vec4,
    pub end_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct PolarityFluxArcMaterial {
    #[uniform(0)]
    pub uniforms: PolarityFluxArcUniforms,
}

impl Material for PolarityFluxArcMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_polarity_flux_arc.wesl".into()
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

#[derive(ShaderType, Debug, Clone, Copy)]
pub struct GaussOverchargeUniforms {
    pub params: Vec4,
    pub core_color: Vec4,
    pub arc_color: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct GaussOverchargeMaterial {
    #[uniform(0)]
    pub uniforms: GaussOverchargeUniforms,
}

impl Material for GaussOverchargeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_gauss_overcharge.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct KineticBulletMaterial {
    #[uniform(0)]
    pub uniforms: BulletShaderUniforms,
}

impl Material for KineticBulletMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_kinetic_bullet.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct BulletTrailUniforms {
    core_color: Vec4,
    wave_color: Vec4,
    params: Vec4,
    style_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct BulletTrailMaterial {
    #[uniform(0)]
    uniforms: BulletTrailUniforms,
}

impl Material for BulletTrailMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_bullet_trail.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct MuzzleFlashUniforms {
    core_color: Vec4,
    edge_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct MuzzleFlashMaterial {
    #[uniform(0)]
    uniforms: MuzzleFlashUniforms,
}

impl Material for MuzzleFlashMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_muzzle_flash.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct ShockwaveUniforms {
    core_color: Vec4,
    edge_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct ShockwaveRingMaterial {
    #[uniform(0)]
    uniforms: ShockwaveUniforms,
}

impl Material for ShockwaveRingMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_shockwave_ring.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct BloodSplatterUniforms {
    core_color: Vec4,
    edge_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct BloodSplatterMaterial {
    #[uniform(0)]
    uniforms: BloodSplatterUniforms,
}

impl Material for BloodSplatterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blood_splatter.wesl".into()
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
struct ExplosionFireballUniforms {
    core_color: Vec4,
    edge_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct ExplosionFireballMaterial {
    #[uniform(0)]
    uniforms: ExplosionFireballUniforms,
}

impl Material for ExplosionFireballMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_explosion_fireball.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct WaterExplosionUniforms {
    core_color: Vec4,
    foam_color: Vec4,
    params: Vec4,
}

#[derive(ShaderType, Debug, Clone)]
pub struct TeleportPortalUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TeleportPortalMaterial {
    #[uniform(0)]
    pub uniforms: TeleportPortalUniforms,
}

impl Material for TeleportPortalMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_teleport_portal.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct WaterExplosionMaterial {
    #[uniform(0)]
    uniforms: WaterExplosionUniforms,
}

impl Material for WaterExplosionMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_water_explosion.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

// -----------------------------------------------------------------------------
// رجیستری متریال و مش تیرهای اختصاصی هر هیرو و سلاح از روی config.ron
// -----------------------------------------------------------------------------

#[derive(Clone)]
pub enum BulletMaterialHandle {
    Vanguard(Handle<VanguardBulletMaterial>),
    Frost(Handle<FrostBulletMaterial>),
    Iron(Handle<IronBulletMaterial>),
    Pyro(Handle<PyroBulletMaterial>),
    Venom(Handle<VenomBulletMaterial>),
    Electric(Handle<ElectricBulletMaterial>),
    Flame(Handle<FlameBulletMaterial>),
    Blade(Handle<BladeBulletMaterial>),
    Graviton(Handle<GravitonBulletMaterial>),
    Boulder(Handle<BoulderBulletMaterial>),
    Dart(Handle<DartBulletMaterial>),
    Pistol(Handle<PistolBulletMaterial>),
    Kinetic(Handle<KineticBulletMaterial>),
    Chrono(Handle<ChronoBulletMaterial>),
    Harpoon(Handle<HarpoonBulletMaterial>),
    Swarm(Handle<SwarmBulletMaterial>),
    Eclipse(Handle<EclipseBulletMaterial>),
    Splinter(Handle<SplinterBulletMaterial>),
    FluxCoil(Handle<FluxCoilBulletMaterial>),
}

#[derive(Clone)]
pub struct CachedBulletVisualAsset {
    pub mesh: Handle<Mesh>,
    pub material: BulletMaterialHandle,
}

#[derive(Resource, Default)]
pub struct BulletVfxRegistry {
    pub entries: HashMap<BulletVfxSource, CachedBulletVisualAsset>,
    pub graviton_charged_mats: Vec<Handle<GravitonBulletMaterial>>,
}

impl BulletVfxRegistry {
    pub fn graviton_charged_material(&self, charge_ratio: f32) -> Option<Handle<GravitonBulletMaterial>> {
        if charge_ratio <= 0.0 || self.graviton_charged_mats.is_empty() {
            return None;
        }
        let max_idx = self.graviton_charged_mats.len() - 1;
        let idx = ((charge_ratio.clamp(0.0, 1.0) * max_idx as f32).ceil() as usize).min(max_idx);
        Some(self.graviton_charged_mats[idx].clone())
    }

    pub fn spawn_bullet_entity(
        &self,
        commands: &mut Commands,
        source: &BulletVfxSource,
        transform: Transform,
        marker: impl Component,
    ) -> Entity {
        let asset = self.entries.get(source).unwrap_or_else(|| {
            panic!(
                "خطای بحرانی VFX: پروفایل تیر برای منبع '{:?}' در BulletVfxRegistry یافت نشد!",
                source
            )
        });
        let mut ent = commands.spawn((
            Mesh3d(asset.mesh.clone()),
            transform,
            Visibility::Visible,
            NotShadowCaster,
            marker,
        ));
        match &asset.material {
            BulletMaterialHandle::Vanguard(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Frost(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Iron(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Pyro(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Venom(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Electric(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Flame(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Blade(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Graviton(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Boulder(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Dart(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Pistol(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Kinetic(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Chrono(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Harpoon(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Swarm(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Eclipse(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::Splinter(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
            BulletMaterialHandle::FluxCoil(h) => {
                ent.insert(MeshMaterial3d(h.clone()));
            }
        }
        ent.id()
    }

    /// اسپاون موجودیت‌های نامرئی برای کامپایل و Prewarm قطعی تمام شیدرهای اختصاصی گلوله (و حالت‌های شارژ Graviton) روی GPU
    pub fn spawn_all_prewarm_dummies<M: Component + Clone>(
        &self,
        commands: &mut Commands,
        transform: Transform,
        marker: M,
    ) {
        for source in self.entries.keys() {
            self.spawn_bullet_entity(commands, source, transform, marker.clone());
        }
        let graviton_key = BulletVfxSource::Hero {
            hero_id: "hero_graviton_warden".to_string(),
            weapon_kind: WeaponKind::RicochetRail,
        };
        if let Some(graviton_asset) = self
            .entries
            .get(&graviton_key)
            .or_else(|| self.entries.values().next())
        {
            for mat_h in &self.graviton_charged_mats {
                commands.spawn((
                    Mesh3d(graviton_asset.mesh.clone()),
                    MeshMaterial3d(mat_h.clone()),
                    transform,
                    Visibility::Visible,
                    NotShadowCaster,
                    marker.clone(),
                ));
            }
        }
    }
}

// -----------------------------------------------------------------------------
// رویدادها و منابع GPU VFX (Hanabi + WESL)
// -----------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum ClientVfxEvent {
    MuzzleSmoke {
        pos: Vec3,
        dir: Vec3,
        vfx_source: BulletVfxSource,
    },
    MagneticTrail {
        start: Vec3,
        end: Vec3,
        vfx_source: BulletVfxSource,
    },
    BulletImpact {
        pos: Vec3,
        bullet_dir: Vec3,
        surface: ImpactSurface,
        vfx_source: BulletVfxSource,
    },
    GrenadeExploded {
        pos: Vec3,
        aoe_radius: f32,
        grenade_kind: GrenadeKind,
        in_water: bool,
        water_y: f32,
        weapon_source: Option<BulletVfxSource>,
    },
    SpawnPondAmbient {
        pos: Vec3,
    },
    SpawnWaterfallSpray {
        pos: Vec3,
    },
    WaterSplash {
        pos: Vec3,
        intensity: f32,
    },
    FlameStreamStep {
        start: Vec3,
        end: Vec3,
        hit_any: bool,
    },
    StaminaDrainSplash {
        pos: Vec3,
        dir: Vec3,
    },
    GrenadeIntercepted {
        pos: Vec3,
        grenade_kind: GrenadeKind,
    },
    StructureDestroyed {
        pos: Vec3,
        is_barrack: bool,
        team_color_rgb: (f32, f32, f32),
    },
    CanopySplinterBurst {
        origin: Vec3,
        dir: Vec3,
        range: f32,
        half_angle_rad: f32,
        splinter_count: u32,
    },
    CanopyGrappleVine {
        start: Vec3,
        end: Vec3,
        duration_secs: f32,
    },
    PolarityFluxArc {
        start: Vec3,
        end: Vec3,
        mode: i8,
    },
    GaussOverchargePulse {
        pos: Vec3,
        radius: f32,
        detonated_count: u32,
    },
}

#[derive(Clone, Debug)]
struct CanopySplinterBurstReq {
    origin: Vec3,
    dir: Vec3,
    range: f32,
    half_angle_rad: f32,
    splinter_count: u32,
}

#[derive(Clone, Debug)]
struct CanopyGrappleVineReq {
    start: Vec3,
    end: Vec3,
    duration_secs: f32,
}

#[derive(Resource, Default)]
struct CanopyVfxQueue {
    bursts: Vec<CanopySplinterBurstReq>,
    vines: Vec<CanopyGrappleVineReq>,
}

#[derive(Clone, Debug)]
struct PolarityFluxArcReq {
    start: Vec3,
    end: Vec3,
    mode: i8,
}

#[derive(Clone, Debug)]
struct GaussOverchargeReq {
    pos: Vec3,
    radius: f32,
    detonated_count: u32,
}

#[derive(Resource, Default)]
struct PolarityVfxQueue {
    arcs: Vec<PolarityFluxArcReq>,
    gauss_pulses: Vec<GaussOverchargeReq>,
}

#[derive(Resource, Default)]
pub struct VfxEventQueue(pub Vec<ClientVfxEvent>);

#[derive(Resource, Default)]
struct VfxMaterialPool {
    free_trail_mats: Vec<Handle<BulletTrailMaterial>>,
    free_flash_mats: Vec<Handle<MuzzleFlashMaterial>>,
    free_ring_mats: Vec<Handle<ShockwaveRingMaterial>>,
    free_blood_mats: Vec<Handle<BloodSplatterMaterial>>,
    free_fireball_mats: Vec<Handle<ExplosionFireballMaterial>>,
    free_water_exp_mats: Vec<Handle<WaterExplosionMaterial>>,
    free_soul_orb_mats: Vec<Handle<SoulOrbMaterial>>,
    free_soul_orb_burst_mats: Vec<Handle<SoulOrbBurstMaterial>>,
    free_snow_track_mats: Vec<Handle<SnowGroundTrackMaterial>>,
    free_snow_spray_mats: Vec<Handle<SnowSprayMaterial>>,
    free_terrain_track_mats: Vec<Handle<TerrainActionTrackMaterial>>,
    free_terrain_spray_mats: Vec<Handle<TerrainActionSprayMaterial>>,
}

// سقف‌های VFX و Poolها تماماً از config.performance خوانده می‌شوند (بدون هیچ مقدار پیش‌فرض کدنویسی‌شده).

#[derive(Resource)]
struct HanabiEffectHandles {
    muzzle_smoke: Handle<EffectAsset>,
    blood_burst: Handle<EffectAsset>,
    stone_dust: Handle<EffectAsset>,
    metal_sparks: Handle<EffectAsset>,
    water_splash: Handle<EffectAsset>,
    pond_ambient_bubbles: Handle<EffectAsset>,
    waterfall_dense_spray: Handle<EffectAsset>,
    explosion_sparks: Handle<EffectAsset>,
    explosion_smoke: Handle<EffectAsset>,
    water_explosion_spray: Handle<EffectAsset>,
    flame_beam_embers: Handle<EffectAsset>,
    flame_beam_smoke: Handle<EffectAsset>,
    toxic_splash_sparks: Handle<EffectAsset>,
    target_tracker_smoke: Handle<EffectAsset>,
    vision_steal_debuff_burst: Handle<EffectAsset>,
    vision_steal_buff_burst: Handle<EffectAsset>,
    stamina_drain_droplets: Handle<EffectAsset>,
    stamina_air_droplet_mesh: Handle<Mesh>,
    stamina_air_droplet_mat: Handle<StandardMaterial>,
    blast_mark_stack_burst: Handle<EffectAsset>,
    venom_slow_stack_burst: Handle<EffectAsset>,
    venom_slow_body_drip: Handle<EffectAsset>,
    static_conduit_stack_burst: Handle<EffectAsset>,
    static_conduit_body_sparks: Handle<EffectAsset>,
    cauterize_stack_burst: Handle<EffectAsset>,
    cauterize_body_sparks: Handle<EffectAsset>,
    momentum_stack_burst: Handle<EffectAsset>,
    momentum_wind_streaks: Handle<EffectAsset>,
    magnetic_lock_stack_burst: Handle<EffectAsset>,
    tremor_stack_burst: Handle<EffectAsset>,
    tremor_shadow_smoke: Handle<EffectAsset>,
    trail_mesh: Handle<Mesh>,
    muzzle_flash_mesh: Handle<Mesh>,
    shockwave_ring_mesh: Handle<Mesh>,
    blood_decal_mesh: Handle<Mesh>,
    blood_air_droplet_mesh: Handle<Mesh>,
    blood_air_droplet_mat: Handle<StandardMaterial>,
    fireball_sphere_mesh: Handle<Mesh>,
    water_geyser_mesh: Handle<Mesh>,
    rock_chunk_mesh: Handle<Mesh>,
    rock_chunk_mat: Handle<StandardMaterial>,
}

#[derive(Component)]
struct RockDebrisChunk {
    velocity: Vec3,
    angular_vel: Vec3,
    timer: Timer,
    base_scale: f32,
    floor_y: f32,
}

#[derive(Component)]
struct OneShotVfxDespawn {
    timer: Timer,
}

#[derive(Component)]
struct OneShotLightFade {
    timer: Timer,
    initial_intensity: f32,
}

#[derive(Component)]
struct BulletTrailInstance {
    timer: Timer,
    mat_handle: Handle<BulletTrailMaterial>,
}

#[derive(Component)]
struct MuzzleFlashInstance {
    timer: Timer,
    mat_handle: Handle<MuzzleFlashMaterial>,
}

#[derive(Component)]
struct ShockwaveRingInstance {
    timer: Timer,
    start_scale: f32,
    end_scale: f32,
    mat_handle: Handle<ShockwaveRingMaterial>,
}

#[derive(Component)]
struct BloodGroundDecal {
    timer: Timer,
    mat_handle: Handle<BloodSplatterMaterial>,
}

#[derive(Component)]
struct ExplosionFireballInstance {
    timer: Timer,
    start_scale: f32,
    end_scale: f32,
    mat_handle: Handle<ExplosionFireballMaterial>,
}

#[derive(Component)]
struct WaterExplosionInstance {
    timer: Timer,
    base_y: f32,
    max_height: f32,
    radius_scale: f32,
    mat_handle: Handle<WaterExplosionMaterial>,
}

pub struct MobaVfxPlugin;

impl Plugin for MobaVfxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HanabiPlugin)
            .add_plugins(MaterialPlugin::<FogOfWarVolumeMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterSurfaceMaterial>::default())
            .add_plugins(MaterialPlugin::<PondWaterMaterial>::default())
            .add_systems(Update, update_pond_water_materials_time)
            .add_systems(Update, update_camp_bonfire_vfx_system)
            .add_plugins(MaterialPlugin::<VanguardBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<FrostBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<IronBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<PyroBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<VenomBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<ElectricBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<FlameBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<FlameBeamMaterial>::default())
            .add_plugins(MaterialPlugin::<ToxicPoolMaterial>::default())
            .add_plugins(MaterialPlugin::<SmokeCloudMaterial>::default())
            .add_plugins(MaterialPlugin::<FireZoneMaterial>::default())
            .add_plugins(MaterialPlugin::<SimorghReincarnationMaterial>::default())
            .add_plugins(MaterialPlugin::<VisionZoneMaterial>::default())
            .add_plugins(MaterialPlugin::<VortexZoneMaterial>::default())
            .add_plugins(MaterialPlugin::<TectonicWallMaterial>::default())
            .add_plugins(MaterialPlugin::<BioNanoZoneMaterial>::default())
            .add_plugins(MaterialPlugin::<StasisDomeMaterial>::default())
            .add_plugins(MaterialPlugin::<ChronoEchoMaterial>::default())
            .add_plugins(MaterialPlugin::<HarpoonTetherMaterial>::default())
            .add_plugins(MaterialPlugin::<LaserTripwireMaterial>::default())
            .add_plugins(MaterialPlugin::<SwarmColonyMaterial>::default())
            .add_plugins(MaterialPlugin::<HoloDecoyMaterial>::default())
            .add_plugins(MaterialPlugin::<EclipseOrbMaterial>::default())
            .add_plugins(MaterialPlugin::<SeedlingTreeMaterial>::default())
            .add_plugins(MaterialPlugin::<CanopySplinterConeMaterial>::default())
            .add_plugins(MaterialPlugin::<CanopyCamoBuffMaterial>::default())
            .add_plugins(MaterialPlugin::<CanopySplinterDebuffMaterial>::default())
            .add_plugins(MaterialPlugin::<CanopyVineMaterial>::default())
            .init_resource::<CanopyVfxQueue>()
            .add_plugins(MaterialPlugin::<PolarityChargeAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<PolarityAnchorMaterial>::default())
            .add_plugins(MaterialPlugin::<PolarityFluxArcMaterial>::default())
            .add_plugins(MaterialPlugin::<GaussOverchargeMaterial>::default())
            .init_resource::<PolarityVfxQueue>()
            .add_plugins(MaterialPlugin::<OverrideHackMaterial>::default())
            .add_plugins(MaterialPlugin::<BlackoutNearsightMaterial>::default())
            .add_plugins(MaterialPlugin::<CampBonfireSolidMaterial>::default())
            .add_plugins(MaterialPlugin::<CampBonfireVfxMaterial>::default())
            .add_plugins(MaterialPlugin::<StructureDestructionVfxMaterial>::default())
            .add_plugins(MaterialPlugin::<StructureDebrisMaterial>::default())
            .add_plugins(MaterialPlugin::<BladeBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<GravitonBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<BoulderBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<DartBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<PistolBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<KineticBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<ChronoBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<HarpoonBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<SwarmBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<EclipseBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<SplinterBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<FluxCoilBulletMaterial>::default())
            .add_plugins(MaterialPlugin::<BulletTrailMaterial>::default())
            .add_plugins(MaterialPlugin::<MuzzleFlashMaterial>::default())
            .add_plugins(MaterialPlugin::<ShockwaveRingMaterial>::default())
            .add_plugins(MaterialPlugin::<BloodSplatterMaterial>::default())
            .add_plugins(MaterialPlugin::<ExplosionFireballMaterial>::default())
            .add_plugins(MaterialPlugin::<WaterExplosionMaterial>::default())
            .add_plugins(MaterialPlugin::<TeleportPortalMaterial>::default())
            .add_plugins(MaterialPlugin::<WeatherRainMaterial>::default())
            .add_plugins(MaterialPlugin::<WeatherSnowMaterial>::default())
            .add_plugins(MaterialPlugin::<TacticalAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<TargetTrackerMaterial>::default())
            .add_plugins(MaterialPlugin::<VisionStealMaterial>::default())
            .add_plugins(MaterialPlugin::<StaminaDrainSplatterMaterial>::default())
            .add_plugins(MaterialPlugin::<BlastMarkMaterial>::default())
            .add_plugins(MaterialPlugin::<VenomSlowMaterial>::default())
            .add_plugins(MaterialPlugin::<VenomSlowSplatterMaterial>::default())
            .add_plugins(MaterialPlugin::<StaticConduitMaterial>::default())
            .add_plugins(MaterialPlugin::<ElectricShockAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<BlazeBurnMaterial>::default())
            .add_plugins(MaterialPlugin::<BlazeFireAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<MomentumIconMaterial>::default())
            .add_plugins(MaterialPlugin::<MomentumWindMaterial>::default())
            .add_plugins(MaterialPlugin::<MomentumOrbMaterial>::default())
            .add_plugins(MaterialPlugin::<MagneticLockMaterial>::default())
            .add_plugins(MaterialPlugin::<MagneticOrbMaterial>::default())
            .add_plugins(MaterialPlugin::<TremorWeakenMaterial>::default())
            .add_plugins(MaterialPlugin::<TremorShadowAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<AutumnLeafMaterial>::default())
            .add_plugins(MaterialPlugin::<GrenadeBodyMaterial>::default())
            .add_plugins(MaterialPlugin::<GrenadeAuraMaterial>::default())
            .add_plugins(MaterialPlugin::<GrenadeInterceptMaterial>::default())
            .add_plugins(MaterialPlugin::<GrenadeInterceptAddMaterial>::default())
            .add_plugins(MaterialPlugin::<SoulOrbMaterial>::default())
            .add_plugins(MaterialPlugin::<SoulOrbBurstMaterial>::default())
            .add_plugins(MaterialPlugin::<ExtendedMaterial<StandardMaterial, SnowAccumulationExtension>>::default())
            .add_plugins(MaterialPlugin::<SnowGroundTrackMaterial>::default())
            .add_plugins(MaterialPlugin::<SnowSprayMaterial>::default())
            .add_plugins(MaterialPlugin::<TerrainActionTrackMaterial>::default())
            .add_plugins(MaterialPlugin::<TerrainActionSprayMaterial>::default())
            .init_resource::<VfxEventQueue>()
            .init_resource::<GrenadeInterceptVfxQueue>()
            .init_resource::<LatestSoulOrbs>()
            .init_resource::<SoulOrbBurstVfxQueue>()
            .init_resource::<GrenadeFlightTrailQueue>()
            .init_resource::<TacticalAuraSyncState>()
            .init_resource::<TargetTrackerSmokeTrailState>()
            .init_resource::<VenomSlowTrailState>()
            .init_resource::<StaticConduitSparkState>()
            .init_resource::<CauterizeSparkState>()
            .init_resource::<MomentumWindTrailState>()
            .init_resource::<TremorSmokeState>()
            .init_resource::<BiomeWalkersState>()
            .init_resource::<SnowAccumulationState>()
            .init_resource::<SnowInteractionRuntimeState>()
            .init_resource::<TerrainActionFxRuntimeState>()
            .init_resource::<TreeImpactQueue>()
            .init_resource::<VfxMaterialPool>()
            .init_resource::<BulletVfxRegistry>()
            .init_resource::<WeatherVfxState>()
            .init_resource::<BulletShaderPrewarmState>()
            .init_resource::<CampBonfireMaterials>()
            .init_resource::<StructureDestructionVfxQueue>()
            .init_resource::<StructureDebrisMeshBank>()
            .add_systems(
                Startup,
                (
                    init_hanabi_vfx_assets_system,
                    init_bullet_vfx_registry_system,
                    init_river_biome_foliage_system,
                    init_camp_bonfires_system,
                    init_structure_debris_mesh_bank_system,
                ),
            )
            .add_systems(
                OnExit(crate::pregame_ui::AppScreenState::InGame),
                (
                    cleanup_ingame_vfx_on_exit_system,
                    cleanup_soul_orb_vfx_on_exit_system,
                    cleanup_structure_destruction_vfx_on_exit_system,
                    cleanup_snow_and_biome_on_exit_system,
                ),
            )
            .add_systems(
                Update,
                (
                    sync_canopy_stalker_vfx_system,
                    update_canopy_burst_and_vine_vfx_system,
                    sync_polarity_engineer_vfx_system,
                    update_polarity_arc_and_gauss_vfx_system,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    prewarm_bullet_vfx_shaders_system,
                    sync_override_hack_and_blackout_vfx_system,
                    process_vfx_events_system,
                    update_vfx_lifetimes_system,
                    update_rock_debris_chunks_system,
                    update_weather_vfx_system,
                    update_snow_accumulation_system,
                    update_tactical_auras_vfx_system,
                    update_target_tracker_vfx_system,
                    update_vision_steal_vfx_system,
                    update_stamina_drain_decals_system,
                    update_blast_mark_vfx_system,
                    update_venom_slow_vfx_system,
                    update_static_conduit_vfx_system,
                    update_cauterize_vfx_system,
                    update_momentum_vfx_system,
                    update_magnetic_lock_vfx_system,
                    update_tremor_vfx_system,
                    update_autumn_leaves_scatter_system,
                    update_grenade_intercept_vfx_system,
                )
                    .chain()
                    .run_if(in_state(crate::pregame_ui::AppScreenState::InGame)),
            )
            .add_systems(
                Update,
                (
                    update_snow_interaction_vfx_system,
                    update_tree_hit_shake_and_snow_system,
                    animate_snow_interaction_vfx_system,
                )
                    .chain()
                    .after(update_snow_accumulation_system)
                    .run_if(in_state(crate::pregame_ui::AppScreenState::InGame)),
            )
            .add_systems(
                Update,
                (
                    update_terrain_action_vfx_system,
                    animate_terrain_action_vfx_system,
                )
                    .chain()
                    .after(update_snow_accumulation_system)
                    .run_if(in_state(crate::pregame_ui::AppScreenState::InGame)),
            )
            .add_systems(
                Update,
                (
                    sync_soul_orbs_vfx_system,
                    update_soul_orb_burst_vfx_system,
                    update_structure_destruction_vfx_system,
                )
                    .chain()
                    .run_if(in_state(crate::pregame_ui::AppScreenState::InGame)),
            );
    }
}

#[derive(SystemParam)]
struct NewHeroBulletMats<'w> {
    kinetic_mats: ResMut<'w, Assets<KineticBulletMaterial>>,
    chrono_mats: ResMut<'w, Assets<ChronoBulletMaterial>>,
    harpoon_mats: ResMut<'w, Assets<HarpoonBulletMaterial>>,
    swarm_mats: ResMut<'w, Assets<SwarmBulletMaterial>>,
    eclipse_mats: ResMut<'w, Assets<EclipseBulletMaterial>>,
    splinter_mats: ResMut<'w, Assets<SplinterBulletMaterial>>,
    flux_coil_mats: ResMut<'w, Assets<FluxCoilBulletMaterial>>,
}

#[allow(clippy::too_many_arguments)]
fn register_bullet_profile(
    registry: &mut BulletVfxRegistry,
    source: BulletVfxSource,
    profile: &WeaponVfxProfile,
    meshes: &mut Assets<Mesh>,
    vanguard_mats: &mut Assets<VanguardBulletMaterial>,
    frost_mats: &mut Assets<FrostBulletMaterial>,
    iron_mats: &mut Assets<IronBulletMaterial>,
    pyro_mats: &mut Assets<PyroBulletMaterial>,
    venom_mats: &mut Assets<VenomBulletMaterial>,
    electric_mats: &mut Assets<ElectricBulletMaterial>,
    flame_mats: &mut Assets<FlameBulletMaterial>,
    blade_mats: &mut Assets<BladeBulletMaterial>,
    graviton_mats: &mut Assets<GravitonBulletMaterial>,
    boulder_mats: &mut Assets<BoulderBulletMaterial>,
    dart_mats: &mut Assets<DartBulletMaterial>,
    pistol_mats: &mut Assets<PistolBulletMaterial>,
    new_mats: &mut NewHeroBulletMats,
) {
    let is_pistol_f = if matches!(
        source,
        BulletVfxSource::Hero {
            weapon_kind: WeaponKind::Pistol,
            ..
        }
    ) {
        1.0
    } else {
        0.0
    };
    let uniforms = BulletShaderUniforms {
        core_color: Vec4::new(
            profile.core_color_rgb.0,
            profile.core_color_rgb.1,
            profile.core_color_rgb.2,
            1.0,
        ),
        edge_color: Vec4::new(
            profile.edge_color_rgb.0,
            profile.edge_color_rgb.1,
            profile.edge_color_rgb.2,
            1.0,
        ),
        params: Vec4::new(0.0, profile.bloom_intensity, profile.pulse_speed, is_pistol_f),
    };

    let mesh = if matches!(
        source,
        BulletVfxSource::Hero {
            weapon_kind: moba_shared::WeaponKind::SpinningBlade,
            ..
        }
    ) {
        meshes.add(Cylinder::new(
            profile.projectile_radius,
            profile.projectile_length,
        ))
    } else if matches!(
        source,
        BulletVfxSource::Hero {
            weapon_kind: moba_shared::WeaponKind::FractureBoulder,
            ..
        }
    ) {
        meshes.add(build_jagged_boulder_mesh(profile.projectile_radius))
    } else if matches!(
        source,
        BulletVfxSource::Hero {
            weapon_kind: moba_shared::WeaponKind::DualImpactDart,
            ..
        }
    ) {
        meshes.add(build_bio_dart_mesh(
            profile.projectile_radius,
            profile.projectile_length,
        ))
    } else {
        meshes.add(Capsule3d::new(
            profile.projectile_radius,
            profile.projectile_length,
        ))
    };

    let material = match profile.shader_path.as_str() {
        "shaders/vfx_vanguard_bullet.wesl" => {
            BulletMaterialHandle::Vanguard(vanguard_mats.add(VanguardBulletMaterial { uniforms }))
        }
        "shaders/vfx_frost_bullet.wesl" => {
            BulletMaterialHandle::Frost(frost_mats.add(FrostBulletMaterial { uniforms }))
        }
        "shaders/vfx_iron_bullet.wesl" => {
            BulletMaterialHandle::Iron(iron_mats.add(IronBulletMaterial { uniforms }))
        }
        "shaders/vfx_pyro_bullet.wesl" => {
            BulletMaterialHandle::Pyro(pyro_mats.add(PyroBulletMaterial { uniforms }))
        }
        "shaders/vfx_venom_bullet.wesl" => {
            BulletMaterialHandle::Venom(venom_mats.add(VenomBulletMaterial { uniforms }))
        }
        "shaders/vfx_electric_bullet.wesl" => {
            BulletMaterialHandle::Electric(electric_mats.add(ElectricBulletMaterial { uniforms }))
        }
        "shaders/vfx_flame_bullet.wesl" => {
            BulletMaterialHandle::Flame(flame_mats.add(FlameBulletMaterial { uniforms }))
        }
        "shaders/vfx_blade_bullet.wesl" => {
            BulletMaterialHandle::Blade(blade_mats.add(BladeBulletMaterial { uniforms }))
        }
        "shaders/vfx_graviton_bullet.wesl" => {
            BulletMaterialHandle::Graviton(graviton_mats.add(GravitonBulletMaterial { uniforms }))
        }
        "shaders/vfx_boulder_bullet.wesl" => {
            BulletMaterialHandle::Boulder(boulder_mats.add(BoulderBulletMaterial { uniforms }))
        }
        "shaders/vfx_dart_bullet.wesl" => {
            BulletMaterialHandle::Dart(dart_mats.add(DartBulletMaterial { uniforms }))
        }
        "shaders/vfx_pistol_bullet.wesl" => {
            BulletMaterialHandle::Pistol(pistol_mats.add(PistolBulletMaterial { uniforms }))
        }
        "shaders/vfx_kinetic_bullet.wesl" => {
            BulletMaterialHandle::Kinetic(new_mats.kinetic_mats.add(KineticBulletMaterial { uniforms }))
        }
        "shaders/vfx_chrono_bullet.wesl" => {
            BulletMaterialHandle::Chrono(new_mats.chrono_mats.add(ChronoBulletMaterial { uniforms }))
        }
        "shaders/vfx_harpoon_bullet.wesl" => {
            BulletMaterialHandle::Harpoon(new_mats.harpoon_mats.add(HarpoonBulletMaterial { uniforms }))
        }
        "shaders/vfx_swarm_bullet.wesl" => {
            BulletMaterialHandle::Swarm(new_mats.swarm_mats.add(SwarmBulletMaterial { uniforms }))
        }
        "shaders/vfx_eclipse_bullet.wesl" => {
            BulletMaterialHandle::Eclipse(new_mats.eclipse_mats.add(EclipseBulletMaterial { uniforms }))
        }
        "shaders/vfx_splinter_bullet.wesl" => {
            BulletMaterialHandle::Splinter(new_mats.splinter_mats.add(SplinterBulletMaterial { uniforms }))
        }
        "shaders/vfx_flux_coil_bullet.wesl" => {
            BulletMaterialHandle::FluxCoil(new_mats.flux_coil_mats.add(FluxCoilBulletMaterial { uniforms }))
        }
        other => panic!(
            "خطای بحرانی VFX: فایل شیدر '{}' در config.ron شناخته شده نیست!",
            other
        ),
    };

    registry
        .entries
        .insert(source, CachedBulletVisualAsset { mesh, material });
}

#[allow(clippy::too_many_arguments)]
fn init_bullet_vfx_registry_system(
    config: Res<GameConfig>,
    mut registry: ResMut<BulletVfxRegistry>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vanguard_mats: ResMut<Assets<VanguardBulletMaterial>>,
    mut frost_mats: ResMut<Assets<FrostBulletMaterial>>,
    mut iron_mats: ResMut<Assets<IronBulletMaterial>>,
    mut pyro_mats: ResMut<Assets<PyroBulletMaterial>>,
    mut venom_mats: ResMut<Assets<VenomBulletMaterial>>,
    mut electric_mats: ResMut<Assets<ElectricBulletMaterial>>,
    mut flame_mats: ResMut<Assets<FlameBulletMaterial>>,
    mut blade_mats: ResMut<Assets<BladeBulletMaterial>>,
    mut graviton_mats: ResMut<Assets<GravitonBulletMaterial>>,
    mut boulder_mats: ResMut<Assets<BoulderBulletMaterial>>,
    mut dart_mats: ResMut<Assets<DartBulletMaterial>>,
    mut pistol_mats: ResMut<Assets<PistolBulletMaterial>>,
    mut new_mats: NewHeroBulletMats,
) {
    registry.graviton_charged_mats.clear();
    if let Some(grav_hero) = config.heroes.iter().find(|h| h.id == "hero_graviton_warden") {
        let base_p = &grav_hero.bullet_vfx.primary;
        let mg = &config.fx.magnetic_lock_vfx;
        let steps = mg.bullet_color_steps.max(1);
        for step in 0..=steps {
            let f = step as f32 / steps as f32;
            let core_r = base_p.core_color_rgb.0 + (mg.bullet_red_core_rgb.0 - base_p.core_color_rgb.0) * f;
            let core_g = base_p.core_color_rgb.1 + (mg.bullet_red_core_rgb.1 - base_p.core_color_rgb.1) * f;
            let core_b = base_p.core_color_rgb.2 + (mg.bullet_red_core_rgb.2 - base_p.core_color_rgb.2) * f;
            let edge_r = base_p.edge_color_rgb.0 + (mg.bullet_red_edge_rgb.0 - base_p.edge_color_rgb.0) * f;
            let edge_g = base_p.edge_color_rgb.1 + (mg.bullet_red_edge_rgb.1 - base_p.edge_color_rgb.1) * f;
            let edge_b = base_p.edge_color_rgb.2 + (mg.bullet_red_edge_rgb.2 - base_p.edge_color_rgb.2) * f;
            let mat = graviton_mats.add(GravitonBulletMaterial {
                uniforms: BulletShaderUniforms {
                    core_color: Vec4::new(core_r, core_g, core_b, 1.0),
                    edge_color: Vec4::new(edge_r, edge_g, edge_b, 1.0),
                    params: Vec4::new(0.0, base_p.bloom_intensity, f, 0.0),
                },
            });
            registry.graviton_charged_mats.push(mat);
        }
    }

    for hero in &config.heroes {
        register_bullet_profile(
            &mut registry,
            BulletVfxSource::Hero {
                hero_id: hero.id.clone(),
                weapon_kind: hero.weapon.weapon_kind,
            },
            &hero.bullet_vfx.primary,
            &mut meshes,
            &mut vanguard_mats,
            &mut frost_mats,
            &mut iron_mats,
            &mut pyro_mats,
        &mut venom_mats,
        &mut electric_mats,
        &mut flame_mats,
        &mut blade_mats,
            &mut graviton_mats,
            &mut boulder_mats,
            &mut dart_mats,
            &mut pistol_mats,
            &mut new_mats,
        );
        register_bullet_profile(
            &mut registry,
            BulletVfxSource::Hero {
                hero_id: hero.id.clone(),
                weapon_kind: WeaponKind::Pistol,
            },
            &hero.bullet_vfx.pistol,
            &mut meshes,
            &mut vanguard_mats,
            &mut frost_mats,
            &mut iron_mats,
            &mut pyro_mats,
        &mut venom_mats,
        &mut electric_mats,
        &mut flame_mats,
        &mut blade_mats,
            &mut graviton_mats,
            &mut boulder_mats,
            &mut dart_mats,
            &mut pistol_mats,
            &mut new_mats,
        );
    }

    register_bullet_profile(
        &mut registry,
        BulletVfxSource::Creep,
        &config.fx.creep_bullet_vfx,
        &mut meshes,
        &mut vanguard_mats,
        &mut frost_mats,
        &mut iron_mats,
        &mut pyro_mats,
        &mut venom_mats,
        &mut electric_mats,
        &mut flame_mats,
        &mut blade_mats,
        &mut graviton_mats,
        &mut boulder_mats,
        &mut dart_mats,
        &mut pistol_mats,
        &mut new_mats,
    );

    register_bullet_profile(
        &mut registry,
        BulletVfxSource::Turret,
        &config.fx.turret_bullet_vfx,
        &mut meshes,
        &mut vanguard_mats,
        &mut frost_mats,
        &mut iron_mats,
        &mut pyro_mats,
        &mut venom_mats,
        &mut electric_mats,
        &mut flame_mats,
        &mut blade_mats,
        &mut graviton_mats,
        &mut boulder_mats,
        &mut dart_mats,
        &mut pistol_mats,
        &mut new_mats,
    );

    let rd = &config.neutral_camps.roshan_dragon;
    let dragon_uniforms = BulletShaderUniforms {
        core_color: Vec4::new(
            rd.fireball_core_color_rgb.0,
            rd.fireball_core_color_rgb.1,
            rd.fireball_core_color_rgb.2,
            1.0,
        ),
        edge_color: Vec4::new(
            rd.fireball_edge_color_rgb.0,
            rd.fireball_edge_color_rgb.1,
            rd.fireball_edge_color_rgb.2,
            1.0,
        ),
        params: Vec4::new(0.0, rd.fireball_bloom_intensity, rd.fireball_pulse_speed, 0.0),
    };
    registry.entries.insert(
        BulletVfxSource::DragonFireball,
        CachedBulletVisualAsset {
            mesh: meshes.add(Sphere::new(rd.fireball_visual_radius)),
            material: BulletMaterialHandle::Pyro(pyro_mats.add(PyroBulletMaterial {
                uniforms: dragon_uniforms,
            })),
        },
    );
}

fn build_burst_effect(
    name: &'static str,
    capacity: u32,
    count: f32,
    spawn_radius: f32,
    speed_min: f32,
    speed_max: f32,
    life_min: f32,
    life_max: f32,
    accel: Vec3,
    drag: f32,
    colors: &[(f32, Vec4)],
    sizes: &[(f32, Vec3)],
) -> EffectAsset {
    let writer = ExprWriter::new();

    let init_pos = SetPositionSphereModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        radius: writer.lit(spawn_radius).expr(),
        dimension: ShapeDimension::Volume,
    };
    let init_vel = SetVelocitySphereModifier {
        center: writer.lit(Vec3::ZERO).expr(),
        speed: writer.lit(speed_min).uniform(writer.lit(speed_max)).expr(),
    };
    let init_life = SetAttributeModifier::new(
        Attribute::LIFETIME,
        writer.lit(life_min).uniform(writer.lit(life_max)).expr(),
    );
    let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.0_f32).expr());

    let update_accel = AccelModifier::new(writer.lit(accel).expr());
    let update_drag = LinearDragModifier::new(writer.lit(drag).expr());

    let mut color_grad: bevy_hanabi::Gradient<Vec4> = bevy_hanabi::Gradient::new();
    for &(k, v) in colors {
        color_grad.add_key(k, v);
    }
    let mut size_grad: bevy_hanabi::Gradient<Vec3> = bevy_hanabi::Gradient::new();
    for &(k, v) in sizes {
        size_grad.add_key(k, v);
    }

    let spawner = SpawnerSettings::once(count.into());
    let module = writer.finish();

    EffectAsset::new(capacity, spawner, module)
        .with_name(name)
        .init(init_pos)
        .init(init_vel)
        .init(init_life)
        .init(init_age)
        .update(update_accel)
        .update(update_drag)
        .render(ColorOverLifetimeModifier::new(color_grad))
        .render(SizeOverLifetimeModifier {
            gradient: size_grad,
            screen_space_size: false,
        })
        .render(OrientModifier {
            mode: OrientMode::ParallelCameraDepthPlane,
            rotation: None,
        })
}

fn init_hanabi_vfx_assets_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    mut effects: ResMut<Assets<EffectAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let tt_cfg = &config.fx.target_tracker_vfx;
    assert_eq!(
        tt_cfg.shader_path.as_str(),
        "shaders/vfx_target_tracker.wesl",
        "fx.target_tracker_vfx.shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let target_tracker_smoke = effects.add(build_burst_effect(
        "target_tracker_smoke",
        tt_cfg.smoke_trail_capacity,
        tt_cfg.smoke_trail_burst_count,
        tt_cfg.smoke_trail_spawn_radius,
        tt_cfg.smoke_trail_speed_min,
        tt_cfg.smoke_trail_speed_max,
        tt_cfg.smoke_trail_lifetime_min_secs,
        tt_cfg.smoke_trail_lifetime_max_secs,
        Vec3::new(0.0, tt_cfg.smoke_trail_rise_accel, 0.0),
        tt_cfg.smoke_trail_drag,
        &[
            (
                0.0,
                Vec4::new(
                    tt_cfg.smoke_trail_color_start_rgba.0,
                    tt_cfg.smoke_trail_color_start_rgba.1,
                    tt_cfg.smoke_trail_color_start_rgba.2,
                    tt_cfg.smoke_trail_color_start_rgba.3,
                ),
            ),
            (
                0.45,
                Vec4::new(
                    tt_cfg.smoke_trail_color_mid_rgba.0,
                    tt_cfg.smoke_trail_color_mid_rgba.1,
                    tt_cfg.smoke_trail_color_mid_rgba.2,
                    tt_cfg.smoke_trail_color_mid_rgba.3,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    tt_cfg.smoke_trail_color_end_rgba.0,
                    tt_cfg.smoke_trail_color_end_rgba.1,
                    tt_cfg.smoke_trail_color_end_rgba.2,
                    tt_cfg.smoke_trail_color_end_rgba.3,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(tt_cfg.smoke_trail_size_start)),
            (0.45, Vec3::splat(tt_cfg.smoke_trail_size_mid)),
            (1.0, Vec3::splat(tt_cfg.smoke_trail_size_end)),
        ],
    ));
    let vs_cfg = &config.fx.vision_steal_vfx;
    assert_eq!(
        vs_cfg.shader_path.as_str(),
        "shaders/vfx_vision_steal.wesl",
        "fx.vision_steal_vfx.shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let vision_steal_debuff_burst = effects.add(build_burst_effect(
        "vision_steal_debuff_burst",
        vs_cfg.stack_burst_capacity,
        vs_cfg.stack_burst_count,
        vs_cfg.stack_burst_spawn_radius,
        vs_cfg.stack_burst_speed_min,
        vs_cfg.stack_burst_speed_max,
        vs_cfg.stack_burst_lifetime_min_secs,
        vs_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        vs_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    vs_cfg.debuff_core_rgb.0 * vs_cfg.debuff_bloom_intensity,
                    vs_cfg.debuff_core_rgb.1 * vs_cfg.debuff_bloom_intensity,
                    vs_cfg.debuff_core_rgb.2 * vs_cfg.debuff_bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    vs_cfg.debuff_edge_rgb.0 * vs_cfg.debuff_bloom_intensity,
                    vs_cfg.debuff_edge_rgb.1 * vs_cfg.debuff_bloom_intensity,
                    vs_cfg.debuff_edge_rgb.2 * vs_cfg.debuff_bloom_intensity,
                    0.7,
                ),
            ),
            (1.0, Vec4::new(vs_cfg.debuff_edge_rgb.0, vs_cfg.debuff_edge_rgb.1, vs_cfg.debuff_edge_rgb.2, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(vs_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(vs_cfg.stack_burst_size_end)),
        ],
    ));
    let vision_steal_buff_burst = effects.add(build_burst_effect(
        "vision_steal_buff_burst",
        vs_cfg.stack_burst_capacity,
        vs_cfg.stack_burst_count,
        vs_cfg.stack_burst_spawn_radius,
        vs_cfg.stack_burst_speed_min,
        vs_cfg.stack_burst_speed_max,
        vs_cfg.stack_burst_lifetime_min_secs,
        vs_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        vs_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    vs_cfg.buff_core_rgb.0 * vs_cfg.buff_bloom_intensity,
                    vs_cfg.buff_core_rgb.1 * vs_cfg.buff_bloom_intensity,
                    vs_cfg.buff_core_rgb.2 * vs_cfg.buff_bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    vs_cfg.buff_edge_rgb.0 * vs_cfg.buff_bloom_intensity,
                    vs_cfg.buff_edge_rgb.1 * vs_cfg.buff_bloom_intensity,
                    vs_cfg.buff_edge_rgb.2 * vs_cfg.buff_bloom_intensity,
                    0.7,
                ),
            ),
            (1.0, Vec4::new(vs_cfg.buff_edge_rgb.0, vs_cfg.buff_edge_rgb.1, vs_cfg.buff_edge_rgb.2, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(vs_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(vs_cfg.stack_burst_size_end)),
        ],
    ));
    let sd_cfg = &config.fx.stamina_drain_vfx;
    assert_eq!(
        sd_cfg.shader_path.as_str(),
        "shaders/vfx_stamina_drain_splatter.wesl",
        "fx.stamina_drain_vfx.shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let stamina_drain_droplets = effects.add(build_burst_effect(
        "stamina_drain_droplets",
        sd_cfg.hanabi_capacity,
        sd_cfg.hanabi_burst_count,
        sd_cfg.hanabi_spawn_radius,
        sd_cfg.hanabi_speed_min,
        sd_cfg.hanabi_speed_max,
        sd_cfg.hanabi_lifetime_min_secs,
        sd_cfg.hanabi_lifetime_max_secs,
        Vec3::new(0.0, sd_cfg.hanabi_gravity_y, 0.0),
        sd_cfg.hanabi_drag,
        &[
            (
                0.0,
                Vec4::new(
                    sd_cfg.core_color_rgb.0 * sd_cfg.bloom_intensity,
                    sd_cfg.core_color_rgb.1 * sd_cfg.bloom_intensity,
                    sd_cfg.core_color_rgb.2 * sd_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.50,
                Vec4::new(
                    sd_cfg.edge_color_rgb.0 * sd_cfg.bloom_intensity * 0.75,
                    sd_cfg.edge_color_rgb.1 * sd_cfg.bloom_intensity * 0.75,
                    sd_cfg.edge_color_rgb.2 * sd_cfg.bloom_intensity * 0.75,
                    0.85,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    sd_cfg.edge_color_rgb.0,
                    sd_cfg.edge_color_rgb.1,
                    sd_cfg.edge_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(sd_cfg.hanabi_size_start)),
            (0.45, Vec3::splat(sd_cfg.hanabi_size_mid)),
            (1.0, Vec3::splat(sd_cfg.hanabi_size_end)),
        ],
    ));
    let stamina_air_droplet_mesh = meshes.add(Sphere::new(sd_cfg.air_droplet_radius));
    let stamina_air_droplet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            sd_cfg.core_color_rgb.0,
            sd_cfg.core_color_rgb.1,
            sd_cfg.core_color_rgb.2,
        ),
        emissive: LinearRgba::new(
            sd_cfg.core_color_rgb.0 * sd_cfg.bloom_intensity,
            sd_cfg.core_color_rgb.1 * sd_cfg.bloom_intensity,
            sd_cfg.core_color_rgb.2 * sd_cfg.bloom_intensity,
            1.0,
        ),
        perceptual_roughness: 0.14,
        metallic: 0.08,
        ..default()
    });

    let bm_cfg = &config.fx.blast_mark_vfx;
    assert_eq!(
        bm_cfg.shader_path.as_str(),
        "shaders/vfx_blast_mark.wesl",
        "fx.blast_mark_vfx.shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let blast_mark_stack_burst = effects.add(build_burst_effect(
        "blast_mark_stack_burst",
        bm_cfg.stack_burst_capacity,
        bm_cfg.stack_burst_count,
        bm_cfg.stack_burst_spawn_radius,
        bm_cfg.stack_burst_speed_min,
        bm_cfg.stack_burst_speed_max,
        bm_cfg.stack_burst_lifetime_min_secs,
        bm_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        bm_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    bm_cfg.core_color_rgb.0 * bm_cfg.bloom_intensity,
                    bm_cfg.core_color_rgb.1 * bm_cfg.bloom_intensity,
                    bm_cfg.core_color_rgb.2 * bm_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    bm_cfg.edge_color_rgb.0 * bm_cfg.bloom_intensity,
                    bm_cfg.edge_color_rgb.1 * bm_cfg.bloom_intensity,
                    bm_cfg.edge_color_rgb.2 * bm_cfg.bloom_intensity,
                    0.75,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    bm_cfg.edge_color_rgb.0,
                    bm_cfg.edge_color_rgb.1,
                    bm_cfg.edge_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(bm_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(bm_cfg.stack_burst_size_end)),
        ],
    ));

    let vn_cfg = &config.fx.venom_slow_vfx;
    assert_eq!(
        vn_cfg.icon_shader_path.as_str(),
        "shaders/vfx_venom_slow.wesl",
        "fx.venom_slow_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        vn_cfg.splatter_shader_path.as_str(),
        "shaders/vfx_venom_slow_splatter.wesl",
        "fx.venom_slow_vfx.splatter_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let venom_slow_stack_burst = effects.add(build_burst_effect(
        "venom_slow_stack_burst",
        vn_cfg.stack_burst_capacity,
        vn_cfg.stack_burst_count,
        vn_cfg.stack_burst_spawn_radius,
        vn_cfg.stack_burst_speed_min,
        vn_cfg.stack_burst_speed_max,
        vn_cfg.stack_burst_lifetime_min_secs,
        vn_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        vn_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    vn_cfg.core_color_rgb.0 * vn_cfg.bloom_intensity,
                    vn_cfg.core_color_rgb.1 * vn_cfg.bloom_intensity,
                    vn_cfg.core_color_rgb.2 * vn_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    vn_cfg.edge_color_rgb.0 * vn_cfg.bloom_intensity,
                    vn_cfg.edge_color_rgb.1 * vn_cfg.bloom_intensity,
                    vn_cfg.edge_color_rgb.2 * vn_cfg.bloom_intensity,
                    0.75,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    vn_cfg.edge_color_rgb.0,
                    vn_cfg.edge_color_rgb.1,
                    vn_cfg.edge_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(vn_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(vn_cfg.stack_burst_size_end)),
        ],
    ));
    let venom_slow_body_drip = effects.add(build_burst_effect(
        "venom_slow_body_drip",
        vn_cfg.body_drip_capacity,
        vn_cfg.body_drip_burst_count,
        vn_cfg.body_drip_spawn_radius,
        vn_cfg.body_drip_speed_min,
        vn_cfg.body_drip_speed_max,
        vn_cfg.body_drip_lifetime_min_secs,
        vn_cfg.body_drip_lifetime_max_secs,
        Vec3::new(0.0, vn_cfg.body_drip_gravity_y, 0.0),
        vn_cfg.body_drip_drag,
        &[
            (
                0.0,
                Vec4::new(
                    vn_cfg.core_color_rgb.0 * vn_cfg.bloom_intensity,
                    vn_cfg.core_color_rgb.1 * vn_cfg.bloom_intensity,
                    vn_cfg.core_color_rgb.2 * vn_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.50,
                Vec4::new(
                    vn_cfg.edge_color_rgb.0 * vn_cfg.bloom_intensity * 0.80,
                    vn_cfg.edge_color_rgb.1 * vn_cfg.bloom_intensity * 0.80,
                    vn_cfg.edge_color_rgb.2 * vn_cfg.bloom_intensity * 0.80,
                    0.85,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    vn_cfg.edge_color_rgb.0,
                    vn_cfg.edge_color_rgb.1,
                    vn_cfg.edge_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(vn_cfg.body_drip_size_start)),
            (0.45, Vec3::splat(vn_cfg.body_drip_size_mid)),
            (1.0, Vec3::splat(vn_cfg.body_drip_size_end)),
        ],
    ));

    let sc_cfg = &config.fx.static_conduit_vfx;
    assert_eq!(
        sc_cfg.icon_shader_path.as_str(),
        "shaders/vfx_static_conduit.wesl",
        "fx.static_conduit_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        sc_cfg.aura_shader_path.as_str(),
        "shaders/vfx_electric_shock_aura.wesl",
        "fx.static_conduit_vfx.aura_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let static_conduit_stack_burst = effects.add(build_burst_effect(
        "static_conduit_stack_burst",
        sc_cfg.stack_burst_capacity,
        sc_cfg.stack_burst_count,
        sc_cfg.stack_burst_spawn_radius,
        sc_cfg.stack_burst_speed_min,
        sc_cfg.stack_burst_speed_max,
        sc_cfg.stack_burst_lifetime_min_secs,
        sc_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        sc_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    sc_cfg.core_color_rgb.0 * sc_cfg.bloom_intensity,
                    sc_cfg.core_color_rgb.1 * sc_cfg.bloom_intensity,
                    sc_cfg.core_color_rgb.2 * sc_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    sc_cfg.edge_color_rgb.0 * sc_cfg.bloom_intensity,
                    sc_cfg.edge_color_rgb.1 * sc_cfg.bloom_intensity,
                    sc_cfg.edge_color_rgb.2 * sc_cfg.bloom_intensity,
                    0.8,
                ),
            ),
            (
                1.0,
                Vec4::new(sc_cfg.edge_color_rgb.0, sc_cfg.edge_color_rgb.1, sc_cfg.edge_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(sc_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(sc_cfg.stack_burst_size_end)),
        ],
    ));
    let static_conduit_body_sparks = effects.add(build_burst_effect(
        "static_conduit_body_sparks",
        sc_cfg.body_spark_capacity,
        sc_cfg.body_spark_burst_count,
        sc_cfg.body_spark_spawn_radius,
        sc_cfg.body_spark_speed_min,
        sc_cfg.body_spark_speed_max,
        sc_cfg.body_spark_lifetime_min_secs,
        sc_cfg.body_spark_lifetime_max_secs,
        Vec3::ZERO,
        sc_cfg.body_spark_drag,
        &[
            (
                0.0,
                Vec4::new(
                    sc_cfg.core_color_rgb.0 * sc_cfg.bloom_intensity,
                    sc_cfg.core_color_rgb.1 * sc_cfg.bloom_intensity,
                    sc_cfg.core_color_rgb.2 * sc_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.50,
                Vec4::new(
                    sc_cfg.edge_color_rgb.0 * sc_cfg.bloom_intensity,
                    sc_cfg.edge_color_rgb.1 * sc_cfg.bloom_intensity,
                    sc_cfg.edge_color_rgb.2 * sc_cfg.bloom_intensity,
                    0.85,
                ),
            ),
            (
                1.0,
                Vec4::new(sc_cfg.edge_color_rgb.0, sc_cfg.edge_color_rgb.1, sc_cfg.edge_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(sc_cfg.body_spark_size_start)),
            (1.0, Vec3::splat(sc_cfg.body_spark_size_end)),
        ],
    ));

    let cz_cfg = &config.fx.cauterize_vfx;
    assert_eq!(
        cz_cfg.icon_shader_path.as_str(),
        "shaders/vfx_blaze_burn.wesl",
        "fx.cauterize_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        cz_cfg.aura_shader_path.as_str(),
        "shaders/vfx_blaze_fire_aura.wesl",
        "fx.cauterize_vfx.aura_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let cauterize_stack_burst = effects.add(build_burst_effect(
        "cauterize_stack_burst",
        cz_cfg.stack_burst_capacity,
        cz_cfg.stack_burst_count,
        cz_cfg.stack_burst_spawn_radius,
        cz_cfg.stack_burst_speed_min,
        cz_cfg.stack_burst_speed_max,
        cz_cfg.stack_burst_lifetime_min_secs,
        cz_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        cz_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    cz_cfg.core_color_rgb.0 * cz_cfg.bloom_intensity,
                    cz_cfg.core_color_rgb.1 * cz_cfg.bloom_intensity,
                    cz_cfg.core_color_rgb.2 * cz_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    cz_cfg.edge_color_rgb.0 * cz_cfg.bloom_intensity,
                    cz_cfg.edge_color_rgb.1 * cz_cfg.bloom_intensity,
                    cz_cfg.edge_color_rgb.2 * cz_cfg.bloom_intensity,
                    0.8,
                ),
            ),
            (
                1.0,
                Vec4::new(cz_cfg.edge_color_rgb.0, cz_cfg.edge_color_rgb.1, cz_cfg.edge_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(cz_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(cz_cfg.stack_burst_size_end)),
        ],
    ));
    let cauterize_body_sparks = effects.add(build_burst_effect(
        "cauterize_body_sparks",
        cz_cfg.body_spark_capacity,
        cz_cfg.body_spark_burst_count,
        cz_cfg.body_spark_spawn_radius,
        cz_cfg.body_spark_speed_min,
        cz_cfg.body_spark_speed_max,
        cz_cfg.body_spark_lifetime_min_secs,
        cz_cfg.body_spark_lifetime_max_secs,
        Vec3::new(0.0, cz_cfg.body_spark_rise_accel, 0.0),
        cz_cfg.body_spark_drag,
        &[
            (
                0.0,
                Vec4::new(
                    cz_cfg.core_color_rgb.0 * cz_cfg.bloom_intensity,
                    cz_cfg.core_color_rgb.1 * cz_cfg.bloom_intensity,
                    cz_cfg.core_color_rgb.2 * cz_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.50,
                Vec4::new(
                    cz_cfg.edge_color_rgb.0 * cz_cfg.bloom_intensity,
                    cz_cfg.edge_color_rgb.1 * cz_cfg.bloom_intensity,
                    cz_cfg.edge_color_rgb.2 * cz_cfg.bloom_intensity,
                    0.85,
                ),
            ),
            (
                1.0,
                Vec4::new(cz_cfg.edge_color_rgb.0, cz_cfg.edge_color_rgb.1, cz_cfg.edge_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(cz_cfg.body_spark_size_start)),
            (1.0, Vec3::splat(cz_cfg.body_spark_size_end)),
        ],
    ));

    let mm_cfg = &config.fx.momentum_vfx;
    assert_eq!(
        mm_cfg.icon_shader_path.as_str(),
        "shaders/vfx_momentum_icon.wesl",
        "fx.momentum_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        mm_cfg.wind_shader_path.as_str(),
        "shaders/vfx_momentum_wind.wesl",
        "fx.momentum_vfx.wind_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        mm_cfg.orb_shader_path.as_str(),
        "shaders/vfx_momentum_orb.wesl",
        "fx.momentum_vfx.orb_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let momentum_stack_burst = effects.add(build_burst_effect(
        "momentum_stack_burst",
        mm_cfg.stack_burst_capacity,
        mm_cfg.stack_burst_count,
        mm_cfg.stack_burst_spawn_radius,
        mm_cfg.stack_burst_speed_min,
        mm_cfg.stack_burst_speed_max,
        mm_cfg.stack_burst_lifetime_min_secs,
        mm_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        mm_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    mm_cfg.core_color_rgb.0 * mm_cfg.bloom_intensity,
                    mm_cfg.core_color_rgb.1 * mm_cfg.bloom_intensity,
                    mm_cfg.core_color_rgb.2 * mm_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    mm_cfg.edge_color_rgb.0 * mm_cfg.bloom_intensity,
                    mm_cfg.edge_color_rgb.1 * mm_cfg.bloom_intensity,
                    mm_cfg.edge_color_rgb.2 * mm_cfg.bloom_intensity,
                    0.80,
                ),
            ),
            (
                1.0,
                Vec4::new(mm_cfg.edge_color_rgb.0, mm_cfg.edge_color_rgb.1, mm_cfg.edge_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(mm_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(mm_cfg.stack_burst_size_end)),
        ],
    ));
    let momentum_wind_streaks = effects.add(build_burst_effect(
        "momentum_wind_streaks",
        mm_cfg.wind_hanabi_capacity,
        mm_cfg.wind_hanabi_burst_count,
        mm_cfg.wind_hanabi_spawn_radius,
        mm_cfg.wind_hanabi_speed_min,
        mm_cfg.wind_hanabi_speed_max,
        mm_cfg.wind_hanabi_lifetime_min_secs,
        mm_cfg.wind_hanabi_lifetime_max_secs,
        Vec3::ZERO,
        mm_cfg.wind_hanabi_drag,
        &[
            (
                0.0,
                Vec4::new(
                    mm_cfg.core_color_rgb.0 * mm_cfg.wind_bloom_intensity,
                    mm_cfg.core_color_rgb.1 * mm_cfg.wind_bloom_intensity,
                    mm_cfg.core_color_rgb.2 * mm_cfg.wind_bloom_intensity,
                    0.90,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    mm_cfg.edge_color_rgb.0 * mm_cfg.wind_bloom_intensity * 0.75,
                    mm_cfg.edge_color_rgb.1 * mm_cfg.wind_bloom_intensity * 0.75,
                    mm_cfg.edge_color_rgb.2 * mm_cfg.wind_bloom_intensity * 0.75,
                    0.55,
                ),
            ),
            (
                1.0,
                Vec4::new(mm_cfg.core_color_rgb.0, mm_cfg.core_color_rgb.1, mm_cfg.core_color_rgb.2, 0.0),
            ),
        ],
        &[
            (0.0, Vec3::splat(mm_cfg.wind_hanabi_size_start)),
            (1.0, Vec3::splat(mm_cfg.wind_hanabi_size_end)),
        ],
    ));

    let mg_cfg = &config.fx.magnetic_lock_vfx;
    assert_eq!(
        mg_cfg.icon_shader_path.as_str(),
        "shaders/vfx_magnetic_lock.wesl",
        "fx.magnetic_lock_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        mg_cfg.orb_shader_path.as_str(),
        "shaders/vfx_magnetic_orb.wesl",
        "fx.magnetic_lock_vfx.orb_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let magnetic_lock_stack_burst = effects.add(build_burst_effect(
        "magnetic_lock_stack_burst",
        mg_cfg.stack_burst_capacity,
        mg_cfg.stack_burst_count,
        mg_cfg.stack_burst_spawn_radius,
        mg_cfg.stack_burst_speed_min,
        mg_cfg.stack_burst_speed_max,
        mg_cfg.stack_burst_lifetime_min_secs,
        mg_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        mg_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    mg_cfg.icon_core_color_rgb.0 * mg_cfg.bloom_intensity,
                    mg_cfg.icon_core_color_rgb.1 * mg_cfg.bloom_intensity,
                    mg_cfg.icon_core_color_rgb.2 * mg_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    mg_cfg.icon_edge_color_rgb.0 * mg_cfg.bloom_intensity,
                    mg_cfg.icon_edge_color_rgb.1 * mg_cfg.bloom_intensity,
                    mg_cfg.icon_edge_color_rgb.2 * mg_cfg.bloom_intensity,
                    0.80,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    mg_cfg.icon_edge_color_rgb.0,
                    mg_cfg.icon_edge_color_rgb.1,
                    mg_cfg.icon_edge_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(mg_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(mg_cfg.stack_burst_size_end)),
        ],
    ));

    let tr_cfg = &config.fx.tremor_vfx;
    assert_eq!(
        tr_cfg.icon_shader_path.as_str(),
        "shaders/vfx_tremor_weaken.wesl",
        "fx.tremor_vfx.icon_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    assert_eq!(
        tr_cfg.aura_shader_path.as_str(),
        "shaders/vfx_tremor_shadow_aura.wesl",
        "fx.tremor_vfx.aura_shader_path در config.ron با مسیر شیدر WESL مطابقت ندارد"
    );
    let tremor_stack_burst = effects.add(build_burst_effect(
        "tremor_stack_burst",
        tr_cfg.stack_burst_capacity,
        tr_cfg.stack_burst_count,
        tr_cfg.stack_burst_spawn_radius,
        tr_cfg.stack_burst_speed_min,
        tr_cfg.stack_burst_speed_max,
        tr_cfg.stack_burst_lifetime_min_secs,
        tr_cfg.stack_burst_lifetime_max_secs,
        Vec3::ZERO,
        tr_cfg.stack_burst_drag,
        &[
            (
                0.0,
                Vec4::new(
                    tr_cfg.icon_core_color_rgb.0 * tr_cfg.bloom_intensity,
                    tr_cfg.icon_core_color_rgb.1 * tr_cfg.bloom_intensity,
                    tr_cfg.icon_core_color_rgb.2 * tr_cfg.bloom_intensity,
                    1.0,
                ),
            ),
            (
                0.55,
                Vec4::new(
                    tr_cfg.aura_magic_rim_rgb.0 * tr_cfg.aura_rim_bloom,
                    tr_cfg.aura_magic_rim_rgb.1 * tr_cfg.aura_rim_bloom,
                    tr_cfg.aura_magic_rim_rgb.2 * tr_cfg.aura_rim_bloom,
                    0.80,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    tr_cfg.aura_shadow_color_rgb.0,
                    tr_cfg.aura_shadow_color_rgb.1,
                    tr_cfg.aura_shadow_color_rgb.2,
                    0.0,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(tr_cfg.stack_burst_size_start)),
            (1.0, Vec3::splat(tr_cfg.stack_burst_size_end)),
        ],
    ));
    let tremor_shadow_smoke = effects.add(build_burst_effect(
        "tremor_shadow_smoke",
        tr_cfg.body_smoke_capacity,
        tr_cfg.body_smoke_burst_count,
        tr_cfg.body_smoke_spawn_radius,
        tr_cfg.body_smoke_speed_min,
        tr_cfg.body_smoke_speed_max,
        tr_cfg.body_smoke_lifetime_min_secs,
        tr_cfg.body_smoke_lifetime_max_secs,
        Vec3::new(0.0, tr_cfg.body_smoke_rise_accel, 0.0),
        tr_cfg.body_smoke_drag,
        &[
            (
                0.0,
                Vec4::new(
                    tr_cfg.body_smoke_color_start_rgba.0,
                    tr_cfg.body_smoke_color_start_rgba.1,
                    tr_cfg.body_smoke_color_start_rgba.2,
                    tr_cfg.body_smoke_color_start_rgba.3,
                ),
            ),
            (
                0.50,
                Vec4::new(
                    tr_cfg.body_smoke_color_mid_rgba.0,
                    tr_cfg.body_smoke_color_mid_rgba.1,
                    tr_cfg.body_smoke_color_mid_rgba.2,
                    tr_cfg.body_smoke_color_mid_rgba.3,
                ),
            ),
            (
                1.0,
                Vec4::new(
                    tr_cfg.body_smoke_color_end_rgba.0,
                    tr_cfg.body_smoke_color_end_rgba.1,
                    tr_cfg.body_smoke_color_end_rgba.2,
                    tr_cfg.body_smoke_color_end_rgba.3,
                ),
            ),
        ],
        &[
            (0.0, Vec3::splat(tr_cfg.body_smoke_size_start)),
            (0.45, Vec3::splat(tr_cfg.body_smoke_size_mid)),
            (1.0, Vec3::splat(tr_cfg.body_smoke_size_end)),
        ],
    ));

    // ۱. دود سریع سر لوله تفنگ (Muzzle Gunsmoke)
    let muzzle_smoke = effects.add(build_burst_effect(
        "muzzle_smoke",
        4096,
        12.0,
        0.04,
        1.6,
        3.6,
        0.22,
        0.50,
        Vec3::new(0.0, 1.5, 0.0),
        4.5,
        &[
            (0.0, Vec4::new(1.8, 1.4, 0.9, 0.55)),
            (0.25, Vec4::new(0.65, 0.65, 0.68, 0.35)),
            (1.0, Vec4::new(0.45, 0.46, 0.50, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.06)),
            (0.5, Vec3::splat(0.18)),
            (1.0, Vec3::splat(0.32)),
        ],
    ));

    // ۲. پاشش خون (برخورد به دشمنان و سربازان)
    let blood_burst = effects.add(build_burst_effect(
        "blood_burst",
        8192,
        24.0,
        0.08,
        2.2,
        5.8,
        0.28,
        0.58,
        Vec3::new(0.0, -14.0, 0.0),
        2.0,
        &[
            (0.0, Vec4::new(2.2, 0.08, 0.08, 0.95)),
            (0.5, Vec4::new(0.95, 0.03, 0.03, 0.85)),
            (1.0, Vec4::new(0.35, 0.01, 0.01, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.09)),
            (0.4, Vec3::splat(0.06)),
            (1.0, Vec3::splat(0.02)),
        ],
    ));

    // ۳. گرد و خاک نرم (برخورد به سنگ، دیوار و کوه)
    let stone_dust = effects.add(build_burst_effect(
        "stone_dust",
        8192,
        18.0,
        0.10,
        1.0,
        2.8,
        0.35,
        0.75,
        Vec3::new(0.0, 0.9, 0.0),
        4.0,
        &[
            (0.0, Vec4::new(0.85, 0.78, 0.66, 0.65)),
            (0.5, Vec4::new(0.62, 0.58, 0.52, 0.35)),
            (1.0, Vec4::new(0.48, 0.46, 0.42, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.08)),
            (0.4, Vec3::splat(0.24)),
            (1.0, Vec3::splat(0.42)),
        ],
    ));

    // ۴. جرقه و ذرات فلزی درخشان (برخورد به اجسام فلزی مثل Turret)
    let metal_sparks = effects.add(build_burst_effect(
        "metal_sparks",
        8192,
        26.0,
        0.06,
        3.5,
        9.0,
        0.18,
        0.42,
        Vec3::new(0.0, -16.0, 0.0),
        1.5,
        &[
            (0.0, Vec4::new(12.0, 7.2, 1.4, 1.0)),
            (0.5, Vec4::new(6.0, 2.2, 0.25, 0.9)),
            (1.0, Vec4::new(1.5, 0.3, 0.05, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.065)),
            (0.5, Vec3::splat(0.045)),
            (1.0, Vec3::splat(0.01)),
        ],
    ));

    // ۵. پاشش قطرات آب (برخورد به آب)
    let water_splash = effects.add(build_burst_effect(
        "water_splash",
        8192,
        22.0,
        0.10,
        2.0,
        5.2,
        0.28,
        0.55,
        Vec3::new(0.0, -12.0, 0.0),
        1.8,
        &[
            (0.0, Vec4::new(1.4, 2.4, 3.0, 0.85)),
            (0.5, Vec4::new(0.75, 0.95, 1.05, 0.55)),
            (1.0, Vec4::new(0.65, 0.90, 1.0, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.075)),
            (0.5, Vec3::splat(0.09)),
            (1.0, Vec3::splat(0.03)),
        ],
    ));

    let explosion_sparks = effects.add(build_burst_effect(
        "explosion_sparks",
        8192,
        48.0,
        0.35,
        6.0,
        16.0,
        0.28,
        0.68,
        Vec3::new(0.0, -14.0, 0.0),
        1.4,
        &[
            (0.0, Vec4::new(18.0, 10.0, 2.2, 1.0)),
            (0.45, Vec4::new(10.0, 3.2, 0.4, 0.95)),
            (1.0, Vec4::new(2.0, 0.3, 0.05, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.11)),
            (0.5, Vec3::splat(0.07)),
            (1.0, Vec3::splat(0.015)),
        ],
    ));

    let explosion_smoke = effects.add(build_burst_effect(
        "explosion_smoke",
        4096,
        24.0,
        0.55,
        1.8,
        5.2,
        0.65,
        1.45,
        Vec3::new(0.0, 2.8, 0.0),
        2.6,
        &[
            (0.0, Vec4::new(1.4, 0.55, 0.15, 0.45)),
            (0.28, Vec4::new(0.24, 0.22, 0.21, 0.42)),
            (1.0, Vec4::new(0.16, 0.16, 0.17, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.32)),
            (0.45, Vec3::splat(0.85)),
            (1.0, Vec3::splat(1.35)),
        ],
    ));

    let water_explosion_spray = effects.add(build_burst_effect(
        "water_explosion_spray",
        8192,
        64.0,
        0.45,
        5.5,
        14.5,
        0.45,
        1.05,
        Vec3::new(0.0, -15.5, 0.0),
        1.2,
        &[
            (0.0, Vec4::new(1.8, 3.2, 3.8, 0.95)),
            (0.45, Vec4::new(0.85, 1.35, 1.55, 0.72)),
            (1.0, Vec4::new(0.75, 0.96, 1.0, 0.0)),
        ],
        &[
            (0.0, Vec3::splat(0.14)),
            (0.45, Vec3::splat(0.22)),
            (1.0, Vec3::splat(0.05)),
        ],
    ));

    let trail_mesh = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
    let muzzle_flash_mesh = meshes.add(Cone {
        radius: 0.35,
        height: 1.0,
    });
    let shockwave_ring_mesh = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
    let blood_decal_mesh = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
    let blood_air_droplet_mesh = meshes.add(Sphere::new(0.026));
    let blood_air_droplet_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.42, 0.015, 0.015),
        perceptual_roughness: 0.18,
        metallic: 0.05,
        ..default()
    });
    let fireball_sphere_mesh = meshes.add(Sphere::new(1.0));
    let water_geyser_mesh = meshes.add(Cone {
        radius: 1.0,
        height: 1.0,
    });

    // ۶. حباب‌ها و جرقه‌های سطح برکه (سبک Crash Bandicoot با Hanabi 0.20)
    let pond_writer = ExprWriter::new();
    let p_init_pos = SetPositionSphereModifier {
        center: pond_writer.lit(Vec3::ZERO).expr(),
        radius: pond_writer.lit(7.5_f32).expr(),
        dimension: ShapeDimension::Volume,
    };
    let p_init_vel = SetVelocitySphereModifier {
        center: pond_writer.lit(Vec3::ZERO).expr(),
        speed: pond_writer.lit(0.25_f32).uniform(pond_writer.lit(0.75_f32)).expr(),
    };
    let p_init_life = SetAttributeModifier::new(
        Attribute::LIFETIME,
        pond_writer.lit(1.2_f32).uniform(pond_writer.lit(2.4_f32)).expr(),
    );
    let p_init_age = SetAttributeModifier::new(Attribute::AGE, pond_writer.lit(0.0_f32).expr());
    let p_accel = AccelModifier::new(pond_writer.lit(Vec3::new(0.0, 0.85, 0.0)).expr());
    let p_drag = LinearDragModifier::new(pond_writer.lit(1.4_f32).expr());

    let mut pond_color_grad: bevy_hanabi::Gradient<Vec4> = bevy_hanabi::Gradient::new();
    pond_color_grad.add_key(0.0, Vec4::new(0.55, 1.85, 1.55, 0.0));
    pond_color_grad.add_key(0.25, Vec4::new(0.65, 2.10, 1.75, 0.78));
    pond_color_grad.add_key(0.80, Vec4::new(0.85, 1.95, 1.65, 0.45));
    pond_color_grad.add_key(1.0, Vec4::new(0.90, 2.00, 1.80, 0.0));

    let mut pond_size_grad: bevy_hanabi::Gradient<Vec3> = bevy_hanabi::Gradient::new();
    pond_size_grad.add_key(0.0, Vec3::splat(0.04));
    pond_size_grad.add_key(0.45, Vec3::splat(0.11));
    pond_size_grad.add_key(1.0, Vec3::splat(0.02));

    let pond_ambient_bubbles = effects.add(
        EffectAsset::new(512, SpawnerSettings::rate(3.5_f32.into()), pond_writer.finish())
            .with_name("pond_ambient_bubbles")
            .init(p_init_pos)
            .init(p_init_vel)
            .init(p_init_life)
            .init(p_init_age)
            .update(p_accel)
            .update(p_drag)
            .render(ColorOverLifetimeModifier::new(pond_color_grad))
            .render(SizeOverLifetimeModifier {
                gradient: pond_size_grad,
                screen_space_size: false,
            })
            .render(OrientModifier {
                mode: OrientMode::ParallelCameraDepthPlane,
                rotation: None,
            }),
    );

    // ۷. افکت متراکم پاشش و اسپری آب در پای آبشار (Dense Water Spray Effect)
    let spray_writer = ExprWriter::new();
    let s_init_pos = SetPositionSphereModifier {
        center: spray_writer.lit(Vec3::ZERO).expr(),
        radius: spray_writer.lit(14.0_f32).expr(),
        dimension: ShapeDimension::Volume,
    };
    let s_init_vel = SetVelocitySphereModifier {
        center: spray_writer.lit(Vec3::new(0.0, -3.5, 0.0)).expr(),
        speed: spray_writer.lit(4.5_f32).uniform(spray_writer.lit(11.5_f32)).expr(),
    };
    let s_init_life = SetAttributeModifier::new(
        Attribute::LIFETIME,
        spray_writer.lit(0.45_f32).uniform(spray_writer.lit(1.05_f32)).expr(),
    );
    let s_init_age = SetAttributeModifier::new(Attribute::AGE, spray_writer.lit(0.0_f32).expr());
    let s_accel = AccelModifier::new(spray_writer.lit(Vec3::new(0.0, -11.5, 0.0)).expr());
    let s_drag = LinearDragModifier::new(spray_writer.lit(1.6_f32).expr());

    let mut spray_color_grad: bevy_hanabi::Gradient<Vec4> = bevy_hanabi::Gradient::new();
    spray_color_grad.add_key(0.0, Vec4::new(0.88, 1.0, 0.99, 0.92));
    spray_color_grad.add_key(0.35, Vec4::new(0.75, 0.96, 0.96, 0.78));
    spray_color_grad.add_key(0.75, Vec4::new(0.65, 0.92, 0.95, 0.35));
    spray_color_grad.add_key(1.0, Vec4::new(0.80, 0.98, 1.0, 0.0));

    let mut spray_size_grad: bevy_hanabi::Gradient<Vec3> = bevy_hanabi::Gradient::new();
    spray_size_grad.add_key(0.0, Vec3::splat(0.14));
    spray_size_grad.add_key(0.35, Vec3::splat(0.28));
    spray_size_grad.add_key(1.0, Vec3::splat(0.06));

    let waterfall_dense_spray = effects.add(
        EffectAsset::new(2048, SpawnerSettings::rate(140.0_f32.into()), spray_writer.finish())
            .with_name("waterfall_dense_spray")
            .init(s_init_pos)
            .init(s_init_vel)
            .init(s_init_life)
            .init(s_init_age)
            .update(s_accel)
            .update(s_drag)
            .render(ColorOverLifetimeModifier::new(spray_color_grad))
            .render(SizeOverLifetimeModifier {
                gradient: spray_size_grad,
                screen_space_size: false,
            })
            .render(OrientModifier {
                mode: OrientMode::ParallelCameraDepthPlane,
                rotation: None,
            }),
    );

    commands.insert_resource(HanabiEffectHandles {
        muzzle_smoke,
        blood_burst,
        stone_dust,
        metal_sparks,
        water_splash,
        pond_ambient_bubbles,
        waterfall_dense_spray,
        explosion_sparks,
        explosion_smoke,
        water_explosion_spray,
        flame_beam_embers: effects.add(build_burst_effect(
            "flame_beam_embers",
            4096,
            10.0,
            0.14,
            2.2,
            5.4,
            0.22,
            0.48,
            Vec3::new(0.0, 4.5, 0.0),
            2.8,
            &[
                (0.0, Vec4::new(7.5, 2.4, 0.25, 1.0)),
                (0.45, Vec4::new(4.5, 0.9, 0.08, 0.9)),
                (1.0, Vec4::new(1.8, 0.15, 0.0, 0.0)),
            ],
            &[
                (0.0, Vec3::new(0.04, 0.09, 0.04)),
                (0.5, Vec3::new(0.03, 0.07, 0.03)),
                (1.0, Vec3::splat(0.01)),
            ],
        )),
        flame_beam_smoke: effects.add(build_burst_effect(
            "flame_beam_smoke",
            4096,
            6.0,
            0.28,
            0.9,
            2.2,
            0.35,
            0.75,
            Vec3::new(0.0, 3.2, 0.0),
            3.5,
            &[
                (0.0, Vec4::new(0.32, 0.14, 0.06, 0.42)),
                (0.35, Vec4::new(0.10, 0.08, 0.07, 0.34)),
                (1.0, Vec4::new(0.04, 0.04, 0.04, 0.0)),
            ],
            &[
                (0.0, Vec3::splat(0.14)),
                (0.5, Vec3::splat(0.34)),
                (1.0, Vec3::splat(0.58)),
            ],
        )),
        toxic_splash_sparks: effects.add(build_burst_effect(
            "toxic_splash_sparks",
            4096,
            22.0,
            0.18,
            2.4,
            6.5,
            0.28,
            0.62,
            Vec3::new(0.0, -11.0, 0.0),
            2.2,
            &[
                (0.0, Vec4::new(2.2, 6.5, 0.6, 1.0)),
                (0.45, Vec4::new(0.6, 3.8, 0.2, 0.9)),
                (1.0, Vec4::new(0.15, 0.9, 0.05, 0.0)),
            ],
            &[
                (0.0, Vec3::splat(0.11)),
                (0.5, Vec3::splat(0.08)),
                (1.0, Vec3::splat(0.02)),
            ],
        )),
        target_tracker_smoke,
        vision_steal_debuff_burst,
        vision_steal_buff_burst,
        stamina_drain_droplets,
        stamina_air_droplet_mesh,
        stamina_air_droplet_mat,
        blast_mark_stack_burst,
        venom_slow_stack_burst,
        venom_slow_body_drip,
        static_conduit_stack_burst,
        static_conduit_body_sparks,
        cauterize_stack_burst,
        cauterize_body_sparks,
        momentum_stack_burst,
        momentum_wind_streaks,
        magnetic_lock_stack_burst,
        tremor_stack_burst,
        tremor_shadow_smoke,
        trail_mesh,
        muzzle_flash_mesh,
        shockwave_ring_mesh,
        blood_decal_mesh,
        blood_air_droplet_mesh,
        blood_air_droplet_mat,
        fireball_sphere_mesh,
        water_geyser_mesh,
        rock_chunk_mesh: meshes.add(build_jagged_boulder_mesh(0.16)),
        rock_chunk_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.08, 0.08, 0.09),
            perceptual_roughness: 0.94,
            metallic: 0.04,
            ..default()
        }),
    });
}

#[derive(SystemParam)]
struct VfxProcessMaterials<'w, 's> {
    trail_materials: ResMut<'w, Assets<BulletTrailMaterial>>,
    flash_materials: ResMut<'w, Assets<MuzzleFlashMaterial>>,
    shockwave_materials: ResMut<'w, Assets<ShockwaveRingMaterial>>,
    blood_materials: ResMut<'w, Assets<BloodSplatterMaterial>>,
    stamina_splatter_materials: ResMut<'w, Assets<StaminaDrainSplatterMaterial>>,
    fireball_materials: ResMut<'w, Assets<ExplosionFireballMaterial>>,
    water_exp_materials: ResMut<'w, Assets<WaterExplosionMaterial>>,
    cam_q: Query<'w, 's, &'static Transform, (With<Camera3d>, With<HanabiMainCamera>)>,
    active_lights_q: Query<'w, 's, (), With<OneShotLightFade>>,
}

fn next_vfx_rand(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed as f32) / (u32::MAX as f32)
}

#[derive(SystemParam)]
struct VfxActiveCounts<'w, 's> {
    one_shot_q: Query<'w, 's, (), With<OneShotVfxDespawn>>,
    trail_q: Query<'w, 's, (), With<BulletTrailInstance>>,
    ring_q: Query<'w, 's, (), With<ShockwaveRingInstance>>,
    decal_q: Query<'w, 's, (), With<BloodGroundDecal>>,
}

fn process_vfx_events_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    handles: Option<Res<HanabiEffectHandles>>,
    mut queue: ResMut<VfxEventQueue>,
    mut pool: ResMut<VfxMaterialPool>,
    mut tree_impacts: ResMut<TreeImpactQueue>,
    active_counts: VfxActiveCounts,
    mut mats: VfxProcessMaterials,
    mut canopy_q: ResMut<CanopyVfxQueue>,
    mut polarity_q: ResMut<PolarityVfxQueue>,
    mut rng_seed: Local<u32>,
) {
    if *rng_seed == 0 {
        *rng_seed = 0xCAFE_BABE;
    }
    if queue.0.is_empty() {
        return;
    }
    let Some(handles) = handles else {
        queue.0.clear();
        return;
    };
    let t = time.elapsed_secs();
    let cam_pos = mats.cam_q.iter().next().map(|tf| tf.translation);
    let mut active_lights = mats.active_lights_q.iter().count();
    let mut active_hanabi = active_counts.one_shot_q.iter().count();
    let mut active_trails = active_counts.trail_q.iter().count();
    let mut active_rings = active_counts.ring_q.iter().count();
    let mut active_decals = active_counts.decal_q.iter().count();
    let perf = &config.performance;
    let max_active_vfx_lights = perf.vfx_max_active_lights;
    let max_active_hanabi = perf.vfx_max_active_hanabi;
    let max_active_trails = perf.vfx_max_active_trails;
    let max_active_rings = perf.vfx_max_active_rings;
    let max_active_blood_decals = perf.vfx_max_active_blood_decals;
    let max_vfx_camera_dist_sq = perf.vfx_max_camera_distance * perf.vfx_max_camera_distance;
    let is_near_camera = |p: Vec3| -> bool {
        cam_pos.map_or(true, |cp| cp.distance_squared(p) <= max_vfx_camera_dist_sq)
    };

    for ev in queue.0.drain(..) {
        match ev {
            ClientVfxEvent::MuzzleSmoke {
                pos,
                dir,
                vfx_source,
            } => {
                if !is_near_camera(pos) {
                    continue;
                }
                let profile = config.resolve_bullet_vfx(&vfx_source);
                let forward = dir.normalize_or_zero();
                let spawn_pos = pos + forward * 0.16;

                let is_hero_shot = matches!(vfx_source, BulletVfxSource::Hero { .. });
                // لایه ۱: دود سر لوله تفنگ (Hanabi فقط برای شلیک هیروها جهت جلوگیری از Churn بافر GPU در نبرد سربازها)
                if is_hero_shot && active_hanabi < max_active_hanabi {
                    active_hanabi += 1;
                    commands.spawn((
                        ParticleEffect::new(handles.muzzle_smoke.clone()),
                        Transform::from_translation(spawn_pos),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(0.65, TimerMode::Once),
                        },
                    ));
                }

                // لایه ۲: شعله ستاره‌ای سر لوله با شیدر WESL اختصاصی (بازیافت از Pool)
                let flash_rot = Quat::from_rotation_arc(Vec3::Y, forward);
                let flash_uniforms = MuzzleFlashUniforms {
                    core_color: Vec4::new(
                        profile.core_color_rgb.0,
                        profile.core_color_rgb.1,
                        profile.core_color_rgb.2,
                        1.0,
                    ),
                    edge_color: Vec4::new(
                        profile.edge_color_rgb.0,
                        profile.edge_color_rgb.1,
                        profile.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(0.0, profile.bloom_intensity, t.fract(), 0.0),
                };
                let flash_mat = if let Some(reused) = pool.free_flash_mats.pop() {
                    if let Some(mut existing) = mats.flash_materials.get_mut(&reused) {
                        existing.uniforms = flash_uniforms;
                    }
                    reused
                } else {
                    mats.flash_materials.add(MuzzleFlashMaterial {
                        uniforms: flash_uniforms,
                    })
                };
                commands.spawn((
                    Mesh3d(handles.muzzle_flash_mesh.clone()),
                    MeshMaterial3d(flash_mat.clone()),
                    Transform {
                        translation: pos + forward * (profile.muzzle_flash_scale * 0.55),
                        rotation: flash_rot,
                        scale: Vec3::splat(profile.muzzle_flash_scale),
                    },
                    NotShadowCaster,
                    MuzzleFlashInstance {
                        timer: Timer::from_seconds(
                            profile.muzzle_flash_lifetime_secs,
                            TimerMode::Once,
                        ),
                        mat_handle: flash_mat,
                    },
                ));

                // لایه ۳: حلقه موج شوک سر لوله (بازیافت از Pool + سقف همزمانی)
                if active_rings < max_active_rings && (is_hero_shot || active_rings < max_active_rings / 2) {
                    active_rings += 1;
                    let ring_uniforms = ShockwaveUniforms {
                        core_color: Vec4::new(
                            profile.core_color_rgb.0,
                            profile.core_color_rgb.1,
                            profile.core_color_rgb.2,
                            1.0,
                        ),
                        edge_color: Vec4::new(
                            profile.edge_color_rgb.0,
                            profile.edge_color_rgb.1,
                            profile.edge_color_rgb.2,
                            1.0,
                        ),
                        params: Vec4::new(0.0, profile.bloom_intensity * 0.75, 8.0, 0.0),
                    };
                    let ring_mat = if let Some(reused) = pool.free_ring_mats.pop() {
                        if let Some(mut existing) = mats.shockwave_materials.get_mut(&reused) {
                            existing.uniforms = ring_uniforms;
                        }
                        reused
                    } else {
                        mats.shockwave_materials.add(ShockwaveRingMaterial {
                            uniforms: ring_uniforms,
                        })
                    };
                    commands.spawn((
                        Mesh3d(handles.shockwave_ring_mesh.clone()),
                        MeshMaterial3d(ring_mat.clone()),
                        Transform {
                            translation: pos + forward * 0.14,
                            rotation: flash_rot,
                            scale: Vec3::splat(profile.muzzle_ring_start_scale),
                        },
                        NotShadowCaster,
                        ShockwaveRingInstance {
                            timer: Timer::from_seconds(
                                profile.muzzle_flash_lifetime_secs * 1.4,
                                TimerMode::Once,
                            ),
                            start_scale: profile.muzzle_ring_start_scale,
                            end_scale: profile.muzzle_ring_end_scale,
                            mat_handle: ring_mat,
                        },
                    ));
                }

                // لایه ۴: نور دینامیک HDR سر لوله تفنگ (فقط برای هیروها و با سقف همزمانی برای حفظ FPS)
                if matches!(vfx_source, BulletVfxSource::Hero { .. })
                    && profile.muzzle_light_intensity > 0.0
                    && active_lights < max_active_vfx_lights
                {
                    active_lights += 1;
                    commands.spawn((
                        PointLight {
                            color: Color::srgb(
                                profile.core_color_rgb.0,
                                profile.core_color_rgb.1,
                                profile.core_color_rgb.2,
                            ),
                            intensity: profile.muzzle_light_intensity,
                            range: profile.muzzle_light_range,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(pos + forward * 0.25),
                        OneShotLightFade {
                            timer: Timer::from_seconds(
                                profile.muzzle_flash_lifetime_secs * 1.35,
                                TimerMode::Once,
                            ),
                            initial_intensity: profile.muzzle_light_intensity,
                        },
                    ));
                }
            }
            ClientVfxEvent::MagneticTrail {
                start,
                end,
                vfx_source,
            } => {
                if !is_near_camera(start) && !is_near_camera(end) {
                    continue;
                }
                let delta = end - start;
                let len = delta.length();
                if len <= 0.08 {
                    continue;
                }
                let profile = config.resolve_bullet_vfx(&vfx_source);
                let dir = delta / len;
                let mid = (start + end) * 0.5;
                let right = dir.cross(Vec3::Y).normalize_or_zero();
                let rot = if right.length_squared() > 0.001 {
                    let up = right.cross(dir).normalize_or_zero();
                    Quat::from_mat3(&Mat3::from_cols(dir, up, right))
                } else {
                    Quat::IDENTITY
                };

                let is_hero_trail = matches!(vfx_source, BulletVfxSource::Hero { .. });
                if active_trails >= max_active_trails || (!is_hero_trail && active_trails >= max_active_trails * 2 / 3) {
                    continue;
                }
                active_trails += 1;
                let trail_uniforms = BulletTrailUniforms {
                    core_color: Vec4::new(
                        profile.core_color_rgb.0,
                        profile.core_color_rgb.1,
                        profile.core_color_rgb.2,
                        1.0,
                    ),
                    wave_color: Vec4::new(
                        profile.edge_color_rgb.0,
                        profile.edge_color_rgb.1,
                        profile.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(0.0, t, profile.trail_wave_freq, profile.trail_wave_amp),
                    style_params: Vec4::new(
                        profile.bloom_intensity * 0.55,
                        profile.trail_style_mode,
                        0.0,
                        0.0,
                    ),
                };
                let mat_handle = if let Some(reused) = pool.free_trail_mats.pop() {
                    if let Some(mut existing) = mats.trail_materials.get_mut(&reused) {
                        existing.uniforms = trail_uniforms;
                    }
                    reused
                } else {
                    mats.trail_materials.add(BulletTrailMaterial {
                        uniforms: trail_uniforms,
                    })
                };

                commands.spawn((
                    Mesh3d(handles.trail_mesh.clone()),
                    MeshMaterial3d(mat_handle.clone()),
                    Transform {
                        translation: mid,
                        rotation: rot,
                        scale: Vec3::new(len, 1.0, profile.trail_width),
                    },
                    NotShadowCaster,
                    BulletTrailInstance {
                        timer: Timer::from_seconds(profile.trail_lifetime_secs, TimerMode::Once),
                        mat_handle,
                    },
                ));
            }
            ClientVfxEvent::BulletImpact {
                pos,
                bullet_dir,
                surface,
                vfx_source,
            } => {
                if !is_near_camera(pos) {
                    continue;
                }
                let profile = config.resolve_bullet_vfx(&vfx_source);
                let (effect_h, lifetime) = match surface {
                    ImpactSurface::Character => (handles.blood_burst.clone(), 0.70),
                    ImpactSurface::StoneWall | ImpactSurface::Building | ImpactSurface::Tree => {
                        (handles.stone_dust.clone(), 0.85)
                    }
                    ImpactSurface::Turret => (handles.metal_sparks.clone(), 0.55),
                    ImpactSurface::Water => (handles.water_splash.clone(), 0.65),
                };

                let is_boulder_hit = matches!(
                    vfx_source,
                    BulletVfxSource::Hero {
                        weapon_kind: moba_shared::WeaponKind::FractureBoulder,
                        ..
                    }
                );
                if surface == ImpactSurface::Tree {
                    tree_impacts.0.push(TreeImpactEvent {
                        impact_pos: pos,
                        bullet_dir,
                        strength: if is_boulder_hit { 1.55 } else { 1.0 },
                    });
                }
                if surface == ImpactSurface::StoneWall || is_boulder_hit {
                    let chunk_count: usize = if is_boulder_hit { 14 } else { 8 };
                    for ci in 0..chunk_count {
                        let a = next_vfx_rand(&mut rng_seed) * std::f32::consts::TAU;
                        let horiz_spd = if is_boulder_hit {
                            3.0 + next_vfx_rand(&mut rng_seed) * 6.4
                        } else {
                            2.2 + next_vfx_rand(&mut rng_seed) * 4.8
                        };
                        let up_spd = if is_boulder_hit {
                            4.2 + next_vfx_rand(&mut rng_seed) * 5.2
                        } else {
                            2.8 + next_vfx_rand(&mut rng_seed) * 4.0
                        };
                        let sc = if is_boulder_hit {
                            0.55 + next_vfx_rand(&mut rng_seed) * 0.95
                        } else {
                            0.42 + next_vfx_rand(&mut rng_seed) * 0.72
                        };
                        let vel = Vec3::new(a.cos() * horiz_spd, up_spd, a.sin() * horiz_spd)
                            - bullet_dir.normalize_or_zero() * (1.2 + (ci % 3) as f32 * 0.4);
                        let ang_vel = Vec3::new(
                            (next_vfx_rand(&mut rng_seed) - 0.5) * 16.0,
                            (next_vfx_rand(&mut rng_seed) - 0.5) * 16.0,
                            (next_vfx_rand(&mut rng_seed) - 0.5) * 16.0,
                        );
                        commands.spawn((
                            Mesh3d(handles.rock_chunk_mesh.clone()),
                            MeshMaterial3d(handles.rock_chunk_mat.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.12)
                                .with_scale(Vec3::splat(sc)),
                            NotShadowCaster,
                            RockDebrisChunk {
                                velocity: vel,
                                angular_vel: ang_vel,
                                timer: Timer::from_seconds(0.65 + next_vfx_rand(&mut rng_seed) * 0.55, TimerMode::Once),
                                base_scale: sc,
                                floor_y: (pos.y - 0.6).max(0.05),
                            },
                        ));
                    }
                }
                let is_hero_impact = matches!(vfx_source, BulletVfxSource::Hero { .. });
                let allow_hanabi_impact = is_hero_impact;
                if allow_hanabi_impact && active_hanabi < max_active_hanabi {
                    active_hanabi += 1;
                    commands.spawn((
                        ParticleEffect::new(effect_h),
                        Transform::from_translation(pos),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(lifetime, TimerMode::Once),
                        },
                    ));
                }

                // حلقه موج برخورد با رنگ و بلوم اختصاصی هیرو (بازیافت از Pool)
                if active_rings < max_active_rings && (is_hero_impact || active_rings < max_active_rings / 2) {
                    active_rings += 1;
                    let imp_ring_uniforms = ShockwaveUniforms {
                        core_color: Vec4::new(
                            profile.core_color_rgb.0,
                            profile.core_color_rgb.1,
                            profile.core_color_rgb.2,
                            1.0,
                        ),
                        edge_color: Vec4::new(
                            profile.edge_color_rgb.0,
                            profile.edge_color_rgb.1,
                            profile.edge_color_rgb.2,
                            1.0,
                        ),
                        params: Vec4::new(0.0, profile.bloom_intensity * 0.85, 10.0, 0.0),
                    };
                    let imp_ring_mat = if let Some(reused) = pool.free_ring_mats.pop() {
                        if let Some(mut existing) = mats.shockwave_materials.get_mut(&reused) {
                            existing.uniforms = imp_ring_uniforms;
                        }
                        reused
                    } else {
                        mats.shockwave_materials.add(ShockwaveRingMaterial {
                            uniforms: imp_ring_uniforms,
                        })
                    };
                    commands.spawn((
                        Mesh3d(handles.shockwave_ring_mesh.clone()),
                        MeshMaterial3d(imp_ring_mat.clone()),
                        Transform::from_translation(pos + Vec3::Y * 0.06)
                            .with_scale(Vec3::splat(0.15)),
                        NotShadowCaster,
                        ShockwaveRingInstance {
                            timer: Timer::from_seconds(
                                profile.impact_ring_lifetime_secs,
                                TimerMode::Once,
                            ),
                            start_scale: 0.15,
                            end_scale: profile.impact_ring_end_scale,
                            mat_handle: imp_ring_mat,
                        },
                    ));
                }

                // نور لحظه‌ای برخورد با بلوم سینماتیک (فقط برای هیروها و با سقف همزمانی)
                if matches!(vfx_source, BulletVfxSource::Hero { .. })
                    && profile.impact_light_intensity > 0.0
                    && active_lights < max_active_vfx_lights
                {
                    active_lights += 1;
                    commands.spawn((
                        PointLight {
                            color: Color::srgb(
                                profile.edge_color_rgb.0,
                                profile.edge_color_rgb.1,
                                profile.edge_color_rgb.2,
                            ),
                            intensity: profile.impact_light_intensity,
                            range: profile.impact_light_range,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(pos + Vec3::Y * 0.15),
                        OneShotLightFade {
                            timer: Timer::from_seconds(
                                profile.impact_ring_lifetime_secs,
                                TimerMode::Once,
                            ),
                            initial_intensity: profile.impact_light_intensity,
                        },
                    ));
                }

                // پاشش واقعی و نامنظم خون در هوا و روی زمین با شیدر WESL
                if surface == ImpactSurface::Character {
                    let bs = &config.fx.blood_splatter_vfx;
                    let dir_flat = Vec3::new(bullet_dir.x, 0.0, bullet_dir.z).normalize_or_zero();
                    let base_dir = if dir_flat == Vec3::ZERO { Vec3::Z } else { dir_flat };

                    // ۱. ذرات فیزیکی خون در هوا فقط برای شلیک هیروها (حذف ۳۰۰+ جسم فیزیکی دینامیک در ثانیه هنگام درگیری سربازان و تاورها)
                    let droplet_count = if is_hero_impact {
                        bs.air_droplet_count.min(4)
                    } else {
                        0
                    };
                    for _ in 0..droplet_count {
                        let r1 = next_vfx_rand(&mut rng_seed);
                        let r2 = next_vfx_rand(&mut rng_seed);
                        let r3 = next_vfx_rand(&mut rng_seed);
                        let yaw_spread = (r1 - 0.5) * 2.2;
                        let spray_dir = (Quat::from_rotation_y(yaw_spread) * base_dir).normalize();
                        let speed = 2.4 + r2 * 4.8;
                        let vel = spray_dir * speed + Vec3::Y * (1.2 + r3 * 2.8);
                        commands.spawn((
                            Mesh3d(handles.blood_air_droplet_mesh.clone()),
                            MeshMaterial3d(handles.blood_air_droplet_mat.clone()),
                            NotShadowCaster,
                            particle_physics_bundle(
                                &config,
                                pos + Vec3::new((r1 - 0.5) * 0.14, (r2 - 0.5) * 0.14, (r3 - 0.5) * 0.14),
                                vel,
                                0.42 + r2 * 0.25,
                                true,
                            ),
                        ));
                    }

                    // ۲. لکه‌های ارگانیک و نامنظم خون روی زمین با شیدر vfx_blood_splatter.wesl (محدودشده برای سربازان)
                    let span = (bs.decal_count_max - bs.decal_count_min + 1).max(1);
                    let raw_count = bs.decal_count_min + ((next_vfx_rand(&mut rng_seed) * span as f32) as u32).min(span - 1);
                    let count = if is_hero_impact {
                        raw_count.min(3)
                    } else if active_decals < max_active_blood_decals / 2 {
                        1
                    } else {
                        0
                    };
                    let ground_y = (pos.y - 0.85).max(0.03);
                    for i in 0..count {
                        let r_ang = next_vfx_rand(&mut rng_seed) * std::f32::consts::TAU;
                        let r_dist = next_vfx_rand(&mut rng_seed) * bs.decal_scatter_radius;
                        let r_rot = next_vfx_rand(&mut rng_seed) * std::f32::consts::TAU;
                        let r_scl = bs.decal_min_scale + next_vfx_rand(&mut rng_seed) * (bs.decal_max_scale - bs.decal_min_scale);
                        let r_stretch = 1.15 + next_vfx_rand(&mut rng_seed) * 0.70;
                        let r_seed = next_vfx_rand(&mut rng_seed) * 100.0;

                        let offset = base_dir * (0.25 + r_dist * 0.85)
                            + Vec3::new(r_ang.cos() * r_dist * 0.65, 0.004 * (i as f32 + 1.0), r_ang.sin() * r_dist * 0.65);

                        if active_decals >= max_active_blood_decals {
                            break;
                        }
                        active_decals += 1;
                        let blood_uniforms = BloodSplatterUniforms {
                            core_color: Vec4::new(bs.core_color_rgb.0, bs.core_color_rgb.1, bs.core_color_rgb.2, 1.0),
                            edge_color: Vec4::new(bs.edge_color_rgb.0, bs.edge_color_rgb.1, bs.edge_color_rgb.2, 1.0),
                            params: Vec4::new(0.0, r_seed, r_stretch, bs.gloss_strength),
                        };
                        let blood_mat = if let Some(reused) = pool.free_blood_mats.pop() {
                            if let Some(mut existing) = mats.blood_materials.get_mut(&reused) {
                                existing.uniforms = blood_uniforms;
                            }
                            reused
                        } else {
                            mats.blood_materials.add(BloodSplatterMaterial {
                                uniforms: blood_uniforms,
                            })
                        };
                        commands.spawn((
                            Mesh3d(handles.blood_decal_mesh.clone()),
                            MeshMaterial3d(blood_mat.clone()),
                            Transform::from_translation(Vec3::new(pos.x, ground_y, pos.z) + offset)
                                .with_rotation(Quat::from_rotation_y(r_rot))
                                .with_scale(Vec3::new(r_scl * r_stretch, 1.0, r_scl)),
                            NotShadowCaster,
                            BloodGroundDecal {
                                timer: Timer::from_seconds(bs.decal_lifetime_secs, TimerMode::Once),
                                mat_handle: blood_mat,
                            },
                        ));
                    }
                }
            }
            ClientVfxEvent::GrenadeExploded {
                pos,
                aoe_radius,
                grenade_kind,
                in_water,
                water_y,
                weapon_source,
            } => {
                let ge = &config.fx.grenade_explosion_vfx;
                let seed = next_vfx_rand(&mut rng_seed) * 50.0;

                if weapon_source.is_none() && grenade_kind != GrenadeKind::Explosive {
                    let (core_rgb, edge_rgb, ring_dur_mult, light_intensity, spawn_smoke_burst, spawn_sparks_burst) = match grenade_kind {
                        GrenadeKind::Smoke => (ge.smoke_color_rgb, (ge.smoke_color_rgb.0 * 0.72, ge.smoke_color_rgb.1 * 0.75, ge.smoke_color_rgb.2 * 0.80), 1.35, 220_000.0, true, false),
                        GrenadeKind::Sonic => (ge.sonic_color_rgb, (1.0, 1.0, 1.0), 1.25, 950_000.0, false, true),
                        GrenadeKind::Fire => (ge.fire_core_rgb, ge.fire_edge_rgb, 1.15, 520_000.0, true, true),
                        GrenadeKind::Slow => (ge.slow_color_rgb, (0.75, 0.96, 1.0), 1.20, 380_000.0, true, false),
                        GrenadeKind::StaminaDrain => (ge.stamina_drain_color_rgb, (1.0, 0.92, 0.45), 1.15, 420_000.0, false, true),
                        GrenadeKind::Disarm => (ge.disarm_color_rgb, (0.45, 0.92, 1.0), 1.20, 560_000.0, false, true),
                        GrenadeKind::Vision => (ge.vision_color_rgb, (0.75, 1.0, 0.88), 1.45, 440_000.0, false, false),
                        GrenadeKind::GravityVortex => (ge.vortex_core_rgb, ge.vortex_ring_rgb, 1.30, 620_000.0, false, true),
                        GrenadeKind::TectonicWall => (ge.wall_crack_rgb, ge.wall_stone_rgb, 1.35, 540_000.0, true, false),
                        GrenadeKind::BioNano => (ge.bionano_heal_rgb, ge.bionano_antiheal_rgb, 1.30, 520_000.0, false, true),
                        GrenadeKind::StasisDome => ((0.20, 0.88, 1.0), (0.62, 0.36, 1.0), 1.35, 580_000.0, false, true),
                        GrenadeKind::LaserTripwire => ((1.0, 0.28, 0.16), (0.20, 0.96, 0.85), 1.15, 520_000.0, false, true),
                        GrenadeKind::HoloDecoy => ((0.22, 0.95, 1.0), (0.86, 0.26, 1.0), 1.25, 560_000.0, false, true),
                        GrenadeKind::EclipseOrb => ((0.38, 0.14, 0.88), (0.85, 0.72, 1.0), 1.55, 620_000.0, false, true),
                        GrenadeKind::SeedlingPod => ((0.22, 0.92, 0.44), (0.68, 0.48, 0.24), 1.25, 520_000.0, false, true),
                        GrenadeKind::GaussOvercharge => ((0.28, 0.85, 1.0), (1.0, 0.80, 0.24), 1.30, 620_000.0, false, true),
                        GrenadeKind::Explosive => unreachable!(),
                    };

                    let ring_mat = mats.shockwave_materials.add(ShockwaveRingMaterial {
                        uniforms: ShockwaveUniforms {
                            core_color: Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, 1.0),
                            edge_color: Vec4::new(edge_rgb.0, edge_rgb.1, edge_rgb.2, 1.0),
                            params: Vec4::new(0.0, ge.fireball_bloom_intensity * 0.55, 10.0, 0.0),
                        },
                    });
                    commands.spawn((
                        Mesh3d(handles.shockwave_ring_mesh.clone()),
                        MeshMaterial3d(ring_mat.clone()),
                        Transform::from_translation(pos + Vec3::Y * 0.14).with_scale(Vec3::splat(0.35)),
                        NotShadowCaster,
                        ShockwaveRingInstance {
                            timer: Timer::from_seconds(ge.shockwave_duration_secs * ring_dur_mult, TimerMode::Once),
                            start_scale: 0.35,
                            end_scale: aoe_radius * 1.15,
                            mat_handle: ring_mat,
                        },
                    ));

                    let fb_uniforms = ExplosionFireballUniforms {
                        core_color: Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, 1.0),
                        edge_color: Vec4::new(edge_rgb.0, edge_rgb.1, edge_rgb.2, 1.0),
                        params: Vec4::new(0.0, ge.fireball_bloom_intensity * 0.65, seed, 0.0),
                    };
                    let fb_mat = if let Some(reused) = pool.free_fireball_mats.pop() {
                        if let Some(mut m) = mats.fireball_materials.get_mut(&reused) {
                            m.uniforms = fb_uniforms;
                        }
                        reused
                    } else {
                        mats.fireball_materials.add(ExplosionFireballMaterial { uniforms: fb_uniforms })
                    };
                    let max_r = (aoe_radius * 0.42).clamp(1.2, 3.6);
                    commands.spawn((
                        Mesh3d(handles.fireball_sphere_mesh.clone()),
                        MeshMaterial3d(fb_mat.clone()),
                        Transform::from_translation(pos + Vec3::Y * 0.55).with_scale(Vec3::splat(0.35)),
                        NotShadowCaster,
                        ExplosionFireballInstance {
                            timer: Timer::from_seconds(ge.fireball_duration_secs * 0.85, TimerMode::Once),
                            start_scale: 0.35,
                            end_scale: max_r,
                            mat_handle: fb_mat,
                        },
                    ));

                    if spawn_sparks_burst {
                        commands.spawn((
                            ParticleEffect::new(handles.explosion_sparks.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.35),
                            Visibility::default(),
                            OneShotVfxDespawn {
                                timer: Timer::from_seconds(0.85, TimerMode::Once),
                            },
                        ));
                    }
                    if spawn_smoke_burst {
                        commands.spawn((
                            ParticleEffect::new(handles.explosion_smoke.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.45),
                            Visibility::default(),
                            OneShotVfxDespawn {
                                timer: Timer::from_seconds(1.25, TimerMode::Once),
                            },
                        ));
                    }

                    commands.spawn((
                        PointLight {
                            color: Color::srgb(core_rgb.0, core_rgb.1, core_rgb.2),
                            intensity: light_intensity,
                            range: (aoe_radius * 2.2).clamp(8.0, 26.0),
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(pos + Vec3::Y * 1.15),
                        OneShotLightFade {
                            timer: Timer::from_seconds(0.35, TimerMode::Once),
                            initial_intensity: light_intensity,
                        },
                    ));
                    continue;
                }

                if in_water {
                    let surface_pos = Vec3::new(pos.x, water_y, pos.z);
                    // ۱. فواره آب با شیدر vfx_water_explosion.wesl (بازیافت از Pool)
                    let w_uniforms = WaterExplosionUniforms {
                        core_color: Vec4::new(ge.water_core_rgb.0, ge.water_core_rgb.1, ge.water_core_rgb.2, 1.0),
                        foam_color: Vec4::new(ge.water_foam_rgb.0, ge.water_foam_rgb.1, ge.water_foam_rgb.2, 1.0),
                        params: Vec4::new(0.0, ge.water_bloom_intensity, seed, 0.0),
                    };
                    let w_mat = if let Some(reused) = pool.free_water_exp_mats.pop() {
                        if let Some(mut m) = mats.water_exp_materials.get_mut(&reused) {
                            m.uniforms = w_uniforms;
                        }
                        reused
                    } else {
                        mats.water_exp_materials.add(WaterExplosionMaterial { uniforms: w_uniforms })
                    };
                    commands.spawn((
                        Mesh3d(handles.water_geyser_mesh.clone()),
                        MeshMaterial3d(w_mat.clone()),
                        Transform::from_translation(surface_pos + Vec3::Y * 0.5)
                            .with_scale(Vec3::new(aoe_radius * 0.38, 0.8, aoe_radius * 0.38)),
                        NotShadowCaster,
                        WaterExplosionInstance {
                            timer: Timer::from_seconds(ge.water_geyser_duration_secs, TimerMode::Once),
                            base_y: water_y,
                            max_height: ge.water_geyser_height,
                            radius_scale: aoe_radius * 0.42,
                            mat_handle: w_mat,
                        },
                    ));

                    // ۲. حلقه موج انفجار روی سطح آب
                    let ring_mat = mats.shockwave_materials.add(ShockwaveRingMaterial {
                        uniforms: ShockwaveUniforms {
                            core_color: Vec4::new(ge.water_foam_rgb.0, ge.water_foam_rgb.1, ge.water_foam_rgb.2, 1.0),
                            edge_color: Vec4::new(ge.water_core_rgb.0, ge.water_core_rgb.1, ge.water_core_rgb.2, 1.0),
                            params: Vec4::new(0.0, ge.water_bloom_intensity * 0.7, 12.0, 0.0),
                        },
                    });
                    commands.spawn((
                        Mesh3d(handles.shockwave_ring_mesh.clone()),
                        MeshMaterial3d(ring_mat.clone()),
                        Transform::from_translation(surface_pos + Vec3::Y * 0.08)
                            .with_scale(Vec3::splat(0.35)),
                        NotShadowCaster,
                        ShockwaveRingInstance {
                            timer: Timer::from_seconds(ge.shockwave_duration_secs * 1.35, TimerMode::Once),
                            start_scale: 0.35,
                            end_scale: aoe_radius * 1.35,
                            mat_handle: ring_mat,
                        },
                    ));

                    // ۳. ذرات اسپری متراکم آب (Hanabi)
                    commands.spawn((
                        ParticleEffect::new(handles.water_explosion_spray.clone()),
                        Transform::from_translation(surface_pos + Vec3::Y * 0.45),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(1.25, TimerMode::Once),
                        },
                    ));

                    // ۴. نور لحظه‌ای فیروزه‌ای انفجار در آب
                    commands.spawn((
                        PointLight {
                            color: Color::srgb(ge.water_core_rgb.0, ge.water_core_rgb.1, ge.water_core_rgb.2),
                            intensity: 260_000.0,
                            range: aoe_radius * 2.5,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(surface_pos + Vec3::Y * 1.2),
                        OneShotLightFade {
                            timer: Timer::from_seconds(0.32, TimerMode::Once),
                            initial_intensity: 260_000.0,
                        },
                    ));
                } else {
                    let is_venom = matches!(
                        weapon_source,
                        Some(BulletVfxSource::Hero { ref hero_id, .. }) if hero_id == "hero_venom_alchemist"
                    );
                    let (core_rgb, edge_rgb, bloom_val) = if let Some(ref src) = weapon_source {
                        let prof = config.resolve_bullet_vfx(src);
                        (prof.core_color_rgb, prof.edge_color_rgb, prof.bloom_intensity)
                    } else {
                        (ge.fireball_core_rgb, ge.fireball_edge_rgb, ge.fireball_bloom_intensity)
                    };

                    // ۱. گنبد انفجار یا پاشش AOE با رنگ اختصاصی سلاح یا نارنجک (بازیافت از Pool)
                    let fb_uniforms = ExplosionFireballUniforms {
                        core_color: Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, 1.0),
                        edge_color: Vec4::new(edge_rgb.0, edge_rgb.1, edge_rgb.2, 1.0),
                        params: Vec4::new(0.0, bloom_val, seed, 0.0),
                    };
                    let fb_mat = if let Some(reused) = pool.free_fireball_mats.pop() {
                        if let Some(mut m) = mats.fireball_materials.get_mut(&reused) {
                            m.uniforms = fb_uniforms;
                        }
                        reused
                    } else {
                        mats.fireball_materials.add(ExplosionFireballMaterial { uniforms: fb_uniforms })
                    };
                    commands.spawn((
                        Mesh3d(handles.fireball_sphere_mesh.clone()),
                        MeshMaterial3d(fb_mat.clone()),
                        Transform::from_translation(pos + Vec3::Y * 0.35)
                            .with_scale(Vec3::splat(0.35)),
                        NotShadowCaster,
                        ExplosionFireballInstance {
                            timer: Timer::from_seconds(ge.fireball_duration_secs, TimerMode::Once),
                            start_scale: 0.35,
                            end_scale: aoe_radius * if is_venom { 0.55 } else { 0.68 },
                            mat_handle: fb_mat,
                        },
                    ));

                    // ۲. حلقه موج شوک روی زمین
                    let ring_mat = mats.shockwave_materials.add(ShockwaveRingMaterial {
                        uniforms: ShockwaveUniforms {
                            core_color: Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, 1.0),
                            edge_color: Vec4::new(edge_rgb.0, edge_rgb.1, edge_rgb.2, 1.0),
                            params: Vec4::new(0.0, bloom_val * 0.85, 14.0, 0.0),
                        },
                    });
                    commands.spawn((
                        Mesh3d(handles.shockwave_ring_mesh.clone()),
                        MeshMaterial3d(ring_mat.clone()),
                        Transform::from_translation(pos + Vec3::Y * 0.12)
                            .with_scale(Vec3::splat(0.30)),
                        NotShadowCaster,
                        ShockwaveRingInstance {
                            timer: Timer::from_seconds(ge.shockwave_duration_secs, TimerMode::Once),
                            start_scale: 0.30,
                            end_scale: aoe_radius * 1.25,
                            mat_handle: ring_mat,
                        },
                    ));

                    // ۳. ذرات Hanabi متناسب با نوع انفجار (پاشش اسیدی یا جرقه و دود آتش)
                    if is_venom {
                        commands.spawn((
                            ParticleEffect::new(handles.toxic_splash_sparks.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.25),
                            Visibility::default(),
                            OneShotVfxDespawn {
                                timer: Timer::from_seconds(0.85, TimerMode::Once),
                            },
                        ));
                    } else {
                        commands.spawn((
                            ParticleEffect::new(handles.explosion_sparks.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.25),
                            Visibility::default(),
                            OneShotVfxDespawn {
                                timer: Timer::from_seconds(0.85, TimerMode::Once),
                            },
                        ));
                        commands.spawn((
                            ParticleEffect::new(handles.explosion_smoke.clone()),
                            Transform::from_translation(pos + Vec3::Y * 0.35),
                            Visibility::default(),
                            OneShotVfxDespawn {
                                timer: Timer::from_seconds(1.65, TimerMode::Once),
                            },
                        ));
                    }

                    // ۴. نور لحظه‌ای متناسب با رنگ افکت
                    commands.spawn((
                        PointLight {
                            color: Color::srgb(core_rgb.0, core_rgb.1, core_rgb.2),
                            intensity: if is_venom { 220_000.0 } else { 340_000.0 },
                            range: aoe_radius * 2.8,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(pos + Vec3::Y * 0.8),
                        OneShotLightFade {
                            timer: Timer::from_seconds(0.28, TimerMode::Once),
                            initial_intensity: if is_venom { 220_000.0 } else { 340_000.0 },
                        },
                    ));
                }
            }
            ClientVfxEvent::SpawnPondAmbient { pos } => {
                commands.spawn((
                    ParticleEffect::new(handles.pond_ambient_bubbles.clone()),
                    Transform::from_translation(pos),
                    Visibility::default(),
                ));
            }
            ClientVfxEvent::FlameStreamStep { start, end, hit_any } => {
                if !is_near_camera(start) && !is_near_camera(end) {
                    continue;
                }
                let mid_pos = start.lerp(end, 0.42);
                if active_hanabi < max_active_hanabi {
                    active_hanabi += 1;
                    commands.spawn((
                        ParticleEffect::new(handles.flame_beam_embers.clone()),
                        Transform::from_translation(mid_pos),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(0.55, TimerMode::Once),
                        },
                    ));
                }
                if active_hanabi < max_active_hanabi {
                    active_hanabi += 1;
                    commands.spawn((
                        ParticleEffect::new(handles.flame_beam_smoke.clone()),
                        Transform::from_translation(start.lerp(end, 0.72)),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(0.85, TimerMode::Once),
                        },
                    ));
                }
                if hit_any && active_hanabi < max_active_hanabi {
                    active_hanabi += 1;
                    commands.spawn((
                        ParticleEffect::new(handles.flame_beam_embers.clone()),
                        Transform::from_translation(end),
                        Visibility::default(),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(0.55, TimerMode::Once),
                        },
                    ));
                }
            }
            ClientVfxEvent::WaterSplash { pos, intensity } => {
                if !is_near_camera(pos) {
                    continue;
                }
                let ge = &config.fx.grenade_explosion_vfx;
                let seed = next_vfx_rand(&mut rng_seed) * 50.0;
                let scale = intensity.clamp(1.0, 3.0);

                // ۱. فواره و تاج آب با شیدر vfx_water_explosion.wesl (بازیافت از Pool)
                let w_uniforms = WaterExplosionUniforms {
                    core_color: Vec4::new(ge.water_core_rgb.0, ge.water_core_rgb.1, ge.water_core_rgb.2, 1.0),
                    foam_color: Vec4::new(ge.water_foam_rgb.0, ge.water_foam_rgb.1, ge.water_foam_rgb.2, 1.0),
                    params: Vec4::new(0.0, ge.water_bloom_intensity * 0.72, seed, 0.0),
                };
                let w_mat = if let Some(reused) = pool.free_water_exp_mats.pop() {
                    if let Some(mut m) = mats.water_exp_materials.get_mut(&reused) {
                        m.uniforms = w_uniforms;
                    }
                    reused
                } else {
                    mats.water_exp_materials.add(WaterExplosionMaterial { uniforms: w_uniforms })
                };
                commands.spawn((
                    Mesh3d(handles.water_geyser_mesh.clone()),
                    MeshMaterial3d(w_mat.clone()),
                    Transform::from_translation(pos + Vec3::Y * 0.25)
                        .with_scale(Vec3::new(0.75 * scale, 0.45, 0.75 * scale)),
                    NotShadowCaster,
                    WaterExplosionInstance {
                        timer: Timer::from_seconds(0.52, TimerMode::Once),
                        base_y: pos.y,
                        max_height: 1.55 * scale,
                        radius_scale: 0.82 * scale,
                        mat_handle: w_mat,
                    },
                ));

                // ۲. حلقه موج پاشش روی سطح آب (vfx_shockwave_ring.wesl)
                let ring_mat = mats.shockwave_materials.add(ShockwaveRingMaterial {
                    uniforms: ShockwaveUniforms {
                        core_color: Vec4::new(ge.water_foam_rgb.0, ge.water_foam_rgb.1, ge.water_foam_rgb.2, 1.0),
                        edge_color: Vec4::new(ge.water_core_rgb.0, ge.water_core_rgb.1, ge.water_core_rgb.2, 1.0),
                        params: Vec4::new(0.0, ge.water_bloom_intensity * 0.55, 10.0, 0.0),
                    },
                });
                commands.spawn((
                    Mesh3d(handles.shockwave_ring_mesh.clone()),
                    MeshMaterial3d(ring_mat.clone()),
                    Transform::from_translation(pos + Vec3::Y * 0.06)
                        .with_scale(Vec3::splat(0.35)),
                    NotShadowCaster,
                    ShockwaveRingInstance {
                        timer: Timer::from_seconds(0.68, TimerMode::Once),
                        start_scale: 0.35,
                        end_scale: 2.6 * scale,
                        mat_handle: ring_mat,
                    },
                ));

                // ۳. ذرات اسپری پاشش آب به اطراف (Hanabi)
                commands.spawn((
                    ParticleEffect::new(handles.water_explosion_spray.clone()),
                    Transform::from_translation(pos + Vec3::Y * 0.22),
                    Visibility::default(),
                    OneShotVfxDespawn {
                        timer: Timer::from_seconds(1.05, TimerMode::Once),
                    },
                ));
            }
            ClientVfxEvent::SpawnWaterfallSpray { pos } => {
                commands.spawn((
                    ParticleEffect::new(handles.waterfall_dense_spray.clone()),
                    Transform::from_translation(pos),
                    Visibility::default(),
                ));
            }
            ClientVfxEvent::GrenadeIntercepted { pos, grenade_kind } => {
                commands.queue(move |world: &mut World| {
                    if let Some(mut q) = world.get_resource_mut::<GrenadeInterceptVfxQueue>() {
                        q.0.push((pos, grenade_kind));
                    }
                });
            }
            ClientVfxEvent::StructureDestroyed {
                pos,
                is_barrack,
                team_color_rgb,
            } => {
                commands.queue(move |world: &mut World| {
                    if let Some(mut q) = world.get_resource_mut::<StructureDestructionVfxQueue>() {
                        q.0.push(PendingStructureDestruction {
                            pos,
                            is_barrack,
                            team_color_rgb,
                        });
                    }
                });
            }
            ClientVfxEvent::CanopySplinterBurst {
                origin,
                dir,
                range,
                half_angle_rad,
                splinter_count,
            } => {
                canopy_q.bursts.push(CanopySplinterBurstReq {
                    origin,
                    dir,
                    range,
                    half_angle_rad,
                    splinter_count,
                });
            }
            ClientVfxEvent::CanopyGrappleVine {
                start,
                end,
                duration_secs,
            } => {
                canopy_q.vines.push(CanopyGrappleVineReq {
                    start,
                    end,
                    duration_secs,
                });
            }
            ClientVfxEvent::PolarityFluxArc { start, end, mode } => {
                polarity_q.arcs.push(PolarityFluxArcReq { start, end, mode });
            }
            ClientVfxEvent::GaussOverchargePulse {
                pos,
                radius,
                detonated_count,
            } => {
                polarity_q.gauss_pulses.push(GaussOverchargeReq {
                    pos,
                    radius,
                    detonated_count,
                });
            }
            ClientVfxEvent::StaminaDrainSplash { pos, dir } => {
                let sd = &config.fx.stamina_drain_vfx;

                // ۱. انفجار ذرات آبی Hanabi با گرانش (پاشش قطرات انرژی استامینا به اطراف)
                commands.spawn((
                    ParticleEffect::new(handles.stamina_drain_droplets.clone()),
                    Transform::from_translation(pos),
                    OneShotVfxDespawn {
                        timer: Timer::from_seconds(
                            sd.hanabi_lifetime_max_secs + sd.hanabi_despawn_margin_secs,
                            TimerMode::Once,
                        ),
                    },
                ));

                // ۲. قطرات سه‌بعدی آبی درخشان در هوا با پرتاب فیزیکی به اطراف (مشابه قطرات خون)
                let dir_flat = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
                let base_dir = if dir_flat == Vec3::ZERO { Vec3::Z } else { dir_flat };
                for _ in 0..sd.air_droplet_count {
                    let r1 = next_vfx_rand(&mut rng_seed);
                    let r2 = next_vfx_rand(&mut rng_seed);
                    let r3 = next_vfx_rand(&mut rng_seed);
                    let yaw_spread = (r1 - 0.5) * std::f32::consts::TAU;
                    let spray_dir = (Quat::from_rotation_y(yaw_spread) * base_dir).normalize();
                    let speed = sd.air_droplet_speed_min
                        + r2 * (sd.air_droplet_speed_max - sd.air_droplet_speed_min);
                    let up_vel = sd.air_droplet_up_min
                        + r3 * (sd.air_droplet_up_max - sd.air_droplet_up_min);
                    let life = sd.air_droplet_lifetime_min_secs
                        + r2 * (sd.air_droplet_lifetime_max_secs - sd.air_droplet_lifetime_min_secs);
                    let vel = spray_dir * speed + Vec3::Y * up_vel;
                    commands.spawn((
                        Mesh3d(handles.stamina_air_droplet_mesh.clone()),
                        MeshMaterial3d(handles.stamina_air_droplet_mat.clone()),
                        NotShadowCaster,
                        particle_physics_bundle(
                            &config,
                            pos + Vec3::new((r1 - 0.5) * 0.16, (r2 - 0.5) * 0.16, (r3 - 0.5) * 0.16),
                            vel,
                            life,
                            true,
                        ),
                    ));
                }

                // ۳. لکه‌های پاشش قطرات آبی روی زمین با شیدر vfx_stamina_drain_splatter.wesl
                let span = (sd.decal_count_max - sd.decal_count_min + 1).max(1);
                let count = sd.decal_count_min
                    + ((next_vfx_rand(&mut rng_seed) * span as f32) as u32).min(span - 1);
                let ground_y = (pos.y - 0.85).max(sd.decal_y_offset);
                for i in 0..count {
                    let r_ang = next_vfx_rand(&mut rng_seed) * std::f32::consts::TAU;
                    let r_dist = next_vfx_rand(&mut rng_seed) * sd.decal_scatter_radius;
                    let r_rot = next_vfx_rand(&mut rng_seed) * std::f32::consts::TAU;
                    let r_scl = sd.decal_min_scale
                        + next_vfx_rand(&mut rng_seed) * (sd.decal_max_scale - sd.decal_min_scale);
                    let r_stretch = 1.12 + next_vfx_rand(&mut rng_seed) * 0.65;
                    let r_seed = next_vfx_rand(&mut rng_seed) * 100.0;
                    let offset = base_dir * (0.20 + r_dist * 0.75)
                        + Vec3::new(
                            r_ang.cos() * r_dist * 0.72,
                            0.004 * (i as f32 + 1.0),
                            r_ang.sin() * r_dist * 0.72,
                        );
                    let mat_h = mats.stamina_splatter_materials.add(StaminaDrainSplatterMaterial {
                        uniforms: StaminaDrainSplatterUniforms {
                            core_color: Vec4::new(
                                sd.core_color_rgb.0,
                                sd.core_color_rgb.1,
                                sd.core_color_rgb.2,
                                sd.bloom_intensity,
                            ),
                            edge_color: Vec4::new(
                                sd.edge_color_rgb.0,
                                sd.edge_color_rgb.1,
                                sd.edge_color_rgb.2,
                                1.0,
                            ),
                            params: Vec4::new(0.0, r_seed, r_stretch, sd.gloss_strength),
                        },
                    });
                    commands.spawn((
                        Mesh3d(handles.blood_decal_mesh.clone()),
                        MeshMaterial3d(mat_h.clone()),
                        Transform::from_translation(Vec3::new(pos.x, ground_y, pos.z) + offset)
                            .with_rotation(Quat::from_rotation_y(r_rot))
                            .with_scale(Vec3::new(r_scl * r_stretch, 1.0, r_scl)),
                        NotShadowCaster,
                        StaminaDrainGroundDecal {
                            timer: Timer::from_seconds(sd.decal_lifetime_secs, TimerMode::Once),
                            mat_handle: mat_h,
                        },
                    ));
                }
            }
        }
    }
}

#[derive(SystemParam)]
struct VfxLifetimeMaterials<'w> {
    vanguard_mats: ResMut<'w, Assets<VanguardBulletMaterial>>,
    frost_mats: ResMut<'w, Assets<FrostBulletMaterial>>,
    iron_mats: ResMut<'w, Assets<IronBulletMaterial>>,
    pyro_mats: ResMut<'w, Assets<PyroBulletMaterial>>,
    pistol_mats: ResMut<'w, Assets<PistolBulletMaterial>>,
    kinetic_mats: ResMut<'w, Assets<KineticBulletMaterial>>,
    dart_mats: ResMut<'w, Assets<DartBulletMaterial>>,
    trail_materials: ResMut<'w, Assets<BulletTrailMaterial>>,
    flash_materials: ResMut<'w, Assets<MuzzleFlashMaterial>>,
    shockwave_materials: ResMut<'w, Assets<ShockwaveRingMaterial>>,
    blood_materials: ResMut<'w, Assets<BloodSplatterMaterial>>,
    fireball_materials: ResMut<'w, Assets<ExplosionFireballMaterial>>,
    water_exp_materials: ResMut<'w, Assets<WaterExplosionMaterial>>,
    teleport_portal_materials: ResMut<'w, Assets<TeleportPortalMaterial>>,
}

#[derive(SystemParam)]
struct ExtraBulletLifetimeMaterials<'w> {
    venom_mats: ResMut<'w, Assets<VenomBulletMaterial>>,
    electric_mats: ResMut<'w, Assets<ElectricBulletMaterial>>,
    flame_mats: ResMut<'w, Assets<FlameBulletMaterial>>,
    blade_mats: ResMut<'w, Assets<BladeBulletMaterial>>,
    boulder_mats: ResMut<'w, Assets<BoulderBulletMaterial>>,
    chrono_mats: ResMut<'w, Assets<ChronoBulletMaterial>>,
    harpoon_mats: ResMut<'w, Assets<HarpoonBulletMaterial>>,
    swarm_mats: ResMut<'w, Assets<SwarmBulletMaterial>>,
    eclipse_mats: ResMut<'w, Assets<EclipseBulletMaterial>>,
    splinter_mats: ResMut<'w, Assets<SplinterBulletMaterial>>,
    flux_coil_mats: ResMut<'w, Assets<FluxCoilBulletMaterial>>,
}

#[derive(SystemParam)]
struct ExtraBulletLifetimeQueries<'w, 's> {
    venom_active_q: Query<'w, 's, (), With<MeshMaterial3d<VenomBulletMaterial>>>,
    electric_active_q: Query<'w, 's, (), With<MeshMaterial3d<ElectricBulletMaterial>>>,
    flame_active_q: Query<'w, 's, (), With<MeshMaterial3d<FlameBulletMaterial>>>,
    blade_active_q: Query<'w, 's, (), With<MeshMaterial3d<BladeBulletMaterial>>>,
    boulder_active_q: Query<'w, 's, (), With<MeshMaterial3d<BoulderBulletMaterial>>>,
    chrono_active_q: Query<'w, 's, (), With<MeshMaterial3d<ChronoBulletMaterial>>>,
    harpoon_active_q: Query<'w, 's, (), With<MeshMaterial3d<HarpoonBulletMaterial>>>,
    swarm_active_q: Query<'w, 's, (), With<MeshMaterial3d<SwarmBulletMaterial>>>,
    eclipse_active_q: Query<'w, 's, (), With<MeshMaterial3d<EclipseBulletMaterial>>>,
    splinter_active_q: Query<'w, 's, (), With<MeshMaterial3d<SplinterBulletMaterial>>>,
    flux_coil_active_q: Query<'w, 's, (), With<MeshMaterial3d<FluxCoilBulletMaterial>>>,
}

#[derive(SystemParam)]
struct VfxLifetimeQueries<'w, 's> {
    one_shot_q: Query<'w, 's, (Entity, &'static mut OneShotVfxDespawn)>,
    light_q: Query<'w, 's, (Entity, &'static mut PointLight, &'static mut OneShotLightFade)>,
    trail_q: Query<'w, 's, (Entity, &'static mut BulletTrailInstance)>,
    flash_q: Query<'w, 's, (Entity, &'static mut MuzzleFlashInstance)>,
    ring_q: Query<'w, 's, (Entity, &'static mut Transform, &'static mut ShockwaveRingInstance), (Without<BloodGroundDecal>, Without<ExplosionFireballInstance>, Without<WaterExplosionInstance>)>,
    fireball_q: Query<'w, 's, (Entity, &'static mut Transform, &'static mut ExplosionFireballInstance), (Without<BloodGroundDecal>, Without<ShockwaveRingInstance>, Without<WaterExplosionInstance>)>,
    water_exp_q: Query<'w, 's, (Entity, &'static mut Transform, &'static mut WaterExplosionInstance), (Without<BloodGroundDecal>, Without<ShockwaveRingInstance>, Without<ExplosionFireballInstance>)>,
    decal_q: Query<'w, 's, (Entity, &'static mut BloodGroundDecal)>,
    vanguard_active_q: Query<'w, 's, (), With<MeshMaterial3d<VanguardBulletMaterial>>>,
    frost_active_q: Query<'w, 's, (), With<MeshMaterial3d<FrostBulletMaterial>>>,
    iron_active_q: Query<'w, 's, (), With<MeshMaterial3d<IronBulletMaterial>>>,
    pyro_active_q: Query<'w, 's, (), With<MeshMaterial3d<PyroBulletMaterial>>>,
    pistol_active_q: Query<'w, 's, (), With<MeshMaterial3d<PistolBulletMaterial>>>,
    kinetic_active_q: Query<'w, 's, (), With<MeshMaterial3d<KineticBulletMaterial>>>,
    dart_active_q: Query<'w, 's, (), With<MeshMaterial3d<DartBulletMaterial>>>,
    portal_active_q: Query<'w, 's, (), With<MeshMaterial3d<TeleportPortalMaterial>>>,
}

#[derive(SystemParam)]
struct HeroPistolVfxCleanupStates<'w> {
    tracker_smoke: ResMut<'w, TargetTrackerSmokeTrailState>,
    venom_trail: ResMut<'w, VenomSlowTrailState>,
    static_sparks: ResMut<'w, StaticConduitSparkState>,
    cauterize_sparks: ResMut<'w, CauterizeSparkState>,
    momentum_wind: ResMut<'w, MomentumWindTrailState>,
    tremor_smoke: ResMut<'w, TremorSmokeState>,
    tactical_auras: ResMut<'w, TacticalAuraSyncState>,
    weather_state: ResMut<'w, WeatherVfxState>,
    material_pool: ResMut<'w, VfxMaterialPool>,
    prewarm_state: ResMut<'w, BulletShaderPrewarmState>,
}

#[derive(SystemParam)]
struct HeroPistolVfxCleanupQueries<'w, 's> {
    tracker_q: Query<'w, 's, Entity, With<TargetTrackerVfxEntity>>,
    vision_q: Query<'w, 's, Entity, With<VisionStealVfxEntity>>,
    stamina_decal_q: Query<'w, 's, Entity, With<StaminaDrainGroundDecal>>,
    blast_mark_q: Query<'w, 's, Entity, With<BlastMarkVfxEntity>>,
    venom_vfx_q: Query<'w, 's, Entity, Or<(With<VenomSlowVfxEntity>, With<VenomSlowGroundDecal>)>>,
    static_vfx_q: Query<'w, 's, Entity, Or<(With<StaticConduitIconEntity>, With<ElectricShockAuraEntity>)>>,
    cauterize_vfx_q: Query<'w, 's, Entity, Or<(With<BlazeBurnIconEntity>, With<BlazeFireAuraEntity>)>>,
    momentum_vfx_q: Query<
        'w,
        's,
        Entity,
        Or<(
            With<MomentumIconEntity>,
            With<MomentumMuzzleOrbEntity>,
            With<MomentumWindWakeEntity>,
        )>,
    >,
    magnetic_vfx_q: Query<
        'w,
        's,
        Entity,
        Or<(With<MagneticLockIconEntity>, With<MagneticMuzzleOrbEntity>)>,
    >,
    tremor_vfx_q: Query<
        'w,
        's,
        Entity,
        Or<(With<TremorWeakenIconEntity>, With<TremorShadowAuraEntity>)>,
    >,
    extra_cleanup_q: Query<
        'w,
        's,
        Entity,
        Or<(
            With<HeroPersistentAuraVfx>,
            With<TransientTacticalAuraVfx>,
            With<RockDebrisChunk>,
            With<BulletShaderPrewarmDummy>,
            With<WeatherRainMesh>,
            With<WeatherRainGroundMesh>,
            With<WeatherSnowMesh>,
        )>,
    >,
}

fn cleanup_ingame_vfx_on_exit_system(
    mut commands: Commands,
    mut queue: ResMut<VfxEventQueue>,
    mut states: HeroPistolVfxCleanupStates,
    hero_vfx: HeroPistolVfxCleanupQueries,
    q: VfxLifetimeQueries,
) {
    queue.0.clear();
    states.tracker_smoke.last_emit_pos.clear();
    states.venom_trail.last_trail_pos.clear();
    states.venom_trail.drip_timers.clear();
    states.static_sparks.spark_timers.clear();
    states.cauterize_sparks.spark_timers.clear();
    states.momentum_wind.last_wind_pos.clear();
    states.tremor_smoke.smoke_timers.clear();
    states.tactical_auras.heroes.clear();
    states.tactical_auras.pending_reflect_pulses.clear();
    states.tactical_auras.pending_lifesteal_heals.clear();
    states.tactical_auras.pending_tactical_pulses.clear();
    states.weather_state.active_weather = None;
    states.weather_state.camera_focus = Vec3::ZERO;
    states.material_pool.free_trail_mats.clear();
    states.material_pool.free_flash_mats.clear();
    states.material_pool.free_ring_mats.clear();
    states.material_pool.free_blood_mats.clear();
    states.material_pool.free_fireball_mats.clear();
    states.material_pool.free_water_exp_mats.clear();
    states.material_pool.free_soul_orb_mats.clear();
    states.material_pool.free_soul_orb_burst_mats.clear();
    states.material_pool.free_snow_track_mats.clear();
    states.material_pool.free_snow_spray_mats.clear();
    states.material_pool.free_terrain_track_mats.clear();
    states.material_pool.free_terrain_spray_mats.clear();
    states.prewarm_state.did_spawn = false;
    for ent in &hero_vfx.extra_cleanup_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.tracker_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.vision_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.stamina_decal_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.blast_mark_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.venom_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.static_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.cauterize_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.momentum_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.magnetic_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &hero_vfx.tremor_vfx_q {
        safe_despawn(&mut commands, ent);
    }
    let mut to_despawn = std::collections::HashSet::new();
    for (ent, _) in &q.one_shot_q {
        to_despawn.insert(ent);
    }
    for (ent, _, _) in &q.light_q {
        to_despawn.insert(ent);
    }
    for (ent, _) in &q.trail_q {
        to_despawn.insert(ent);
    }
    for (ent, _) in &q.flash_q {
        to_despawn.insert(ent);
    }
    for (ent, _, _) in &q.ring_q {
        to_despawn.insert(ent);
    }
    for (ent, _, _) in &q.fireball_q {
        to_despawn.insert(ent);
    }
    for (ent, _, _) in &q.water_exp_q {
        to_despawn.insert(ent);
    }
    for (ent, _) in &q.decal_q {
        to_despawn.insert(ent);
    }
    for ent in to_despawn {
        commands.entity(ent).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
fn update_vfx_lifetimes_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut mats: VfxLifetimeMaterials,
    mut extra_mats: ExtraBulletLifetimeMaterials,
    mut q: VfxLifetimeQueries,
    extra_q: ExtraBulletLifetimeQueries,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }
    let dt = time.delta();
    let t = time.elapsed_secs();

    // فقط متریال‌هایی که واقعاً در صحنه فعال هستند آپدیت می‌شوند تا از آپلود بی‌مورد بافر GPU جلوگیری شود
    if !q.vanguard_active_q.is_empty() {
        for (_, mat) in mats.vanguard_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.frost_active_q.is_empty() {
        for (_, mat) in mats.frost_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.iron_active_q.is_empty() {
        for (_, mat) in mats.iron_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.pyro_active_q.is_empty() {
        for (_, mat) in mats.pyro_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.pistol_active_q.is_empty() {
        for (_, mat) in mats.pistol_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.kinetic_active_q.is_empty() {
        for (_, mat) in mats.kinetic_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.dart_active_q.is_empty() {
        for (_, mat) in mats.dart_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.venom_active_q.is_empty() {
        for (_, mat) in extra_mats.venom_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.electric_active_q.is_empty() {
        for (_, mat) in extra_mats.electric_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.flame_active_q.is_empty() {
        for (_, mat) in extra_mats.flame_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.blade_active_q.is_empty() {
        for (_, mat) in extra_mats.blade_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.boulder_active_q.is_empty() {
        for (_, mat) in extra_mats.boulder_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.chrono_active_q.is_empty() {
        for (_, mat) in extra_mats.chrono_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.harpoon_active_q.is_empty() {
        for (_, mat) in extra_mats.harpoon_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.swarm_active_q.is_empty() {
        for (_, mat) in extra_mats.swarm_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.eclipse_active_q.is_empty() {
        for (_, mat) in extra_mats.eclipse_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.splinter_active_q.is_empty() {
        for (_, mat) in extra_mats.splinter_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !extra_q.flux_coil_active_q.is_empty() {
        for (_, mat) in extra_mats.flux_coil_mats.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }
    if !q.portal_active_q.is_empty() {
        for (_, mat) in mats.teleport_portal_materials.iter_mut() {
            mat.uniforms.params.x = t;
        }
    }

    for (ent, mut os) in &mut q.one_shot_q {
        os.timer.tick(dt);
        if os.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut light, mut fade) in &mut q.light_q {
        fade.timer.tick(dt);
        let rem = (1.0 - fade.timer.fraction()).clamp(0.0, 1.0);
        light.intensity = fade.initial_intensity * rem * rem;
        if fade.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut tr) in &mut q.trail_q {
        tr.timer.tick(dt);
        let frac = tr.timer.fraction();
        if let Some(mut mat) = mats.trail_materials.get_mut(&tr.mat_handle) {
            mat.uniforms.params.x = frac;
            mat.uniforms.params.y = t;
        }
        if tr.timer.is_finished() {
            if pool.free_trail_mats.len() < config.performance.vfx_max_pooled_trail_mats {
                pool.free_trail_mats.push(tr.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut fl) in &mut q.flash_q {
        fl.timer.tick(dt);
        let frac = fl.timer.fraction();
        if let Some(mut mat) = mats.flash_materials.get_mut(&fl.mat_handle) {
            mat.uniforms.params.x = frac;
        }
        if fl.timer.is_finished() {
            if pool.free_flash_mats.len() < config.performance.vfx_max_pooled_flash_mats {
                pool.free_flash_mats.push(fl.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut tf, mut ring) in &mut q.ring_q {
        ring.timer.tick(dt);
        let frac = ring.timer.fraction();
        let ease = 1.0 - (1.0 - frac).powi(2);
        let s = ring.start_scale.lerp(ring.end_scale, ease);
        tf.scale = Vec3::splat(s);
        if let Some(mut mat) = mats.shockwave_materials.get_mut(&ring.mat_handle) {
            mat.uniforms.params.x = frac;
        }
        if ring.timer.is_finished() {
            if pool.free_ring_mats.len() < config.performance.vfx_max_pooled_ring_mats {
                pool.free_ring_mats.push(ring.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut tf, mut fb) in &mut q.fireball_q {
        fb.timer.tick(dt);
        let frac = fb.timer.fraction();
        let ease = 1.0 - (1.0 - frac).powi(3);
        let s = fb.start_scale.lerp(fb.end_scale, ease);
        tf.scale = Vec3::splat(s);
        if let Some(mut mat) = mats.fireball_materials.get_mut(&fb.mat_handle) {
            mat.uniforms.params.x = frac;
        }
        if fb.timer.is_finished() {
            if pool.free_fireball_mats.len() < 32 {
                pool.free_fireball_mats.push(fb.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut tf, mut we) in &mut q.water_exp_q {
        we.timer.tick(dt);
        let frac = we.timer.fraction();
        let rise = (frac * std::f32::consts::PI).sin().clamp(0.05, 1.0);
        let h = we.max_height * rise;
        tf.translation.y = we.base_y + h * 0.5;
        tf.scale = Vec3::new(we.radius_scale * (0.7 + frac * 0.6), h, we.radius_scale * (0.7 + frac * 0.6));
        if let Some(mut mat) = mats.water_exp_materials.get_mut(&we.mat_handle) {
            mat.uniforms.params.x = frac;
        }
        if we.timer.is_finished() {
            if pool.free_water_exp_mats.len() < 32 {
                pool.free_water_exp_mats.push(we.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    for (ent, mut dec) in &mut q.decal_q {
        dec.timer.tick(dt);
        let frac = dec.timer.fraction();
        if let Some(mut mat) = mats.blood_materials.get_mut(&dec.mat_handle) {
            mat.uniforms.params.x = frac;
        }
        if dec.timer.is_finished() {
            if pool.free_blood_mats.len() < config.performance.vfx_max_pooled_blood_mats {
                pool.free_blood_mats.push(dec.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }
}

// -----------------------------------------------------------------------------
// ساخت مش سه‌بعدی دره عمیق پرپیچ‌وخم (شمال‌غرب به جنوب‌شرق) و سطح رودخانه
// -----------------------------------------------------------------------------

pub fn build_canyon_terrain_and_river_meshes(
    canyon: &moba_shared::CanyonConfig,
    biome: &moba_shared::MapBiomeConfig,
    terrain_size: (f32, f32),
    elevation_zones: &[moba_shared::ElevationZoneDef],
) -> (Mesh, Mesh) {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let nx: usize = canyon.grid_resolution.0.max(32) as usize;
    let nz: usize = canyon.grid_resolution.1.max(32) as usize;
    let half_x = terrain_size.0 * 0.5;
    let half_z = terrain_size.1 * 0.5;
    let min_x = -half_x;
    let max_x = half_x;
    let min_z = -half_z;
    let max_z = half_z;
    let dx = (max_x - min_x) / (nx as f32);
    let dz = (max_z - min_z) / (nz as f32);

    let cols = nx + 1;
    let rows = nz + 1;
    let v_count = cols * rows;

    // پیش‌محاسبه فاصله دقیق لبه دره (canyon_edge_distance > 0 یعنی داخل دره) در تمام گره‌های شبکه
    let has_depressed_zones = elevation_zones
        .iter()
        .any(|z| z.vertices.len() >= 3 && z.elevation < -0.05);
    let mut edge_dists: Vec<f32> = Vec::with_capacity(v_count);
    let mut dep_dists: Vec<f32> = Vec::with_capacity(if has_depressed_zones { v_count } else { 0 });
    let mut grid_heights: Vec<f32> = Vec::with_capacity(v_count);
    for iz in 0..rows {
        let z = min_z + (iz as f32) * dz;
        for ix in 0..cols {
            let x = min_x + (ix as f32) * dx;
            edge_dists.push(moba_shared::canyon_edge_distance(canyon, x, z));
            if has_depressed_zones {
                dep_dists.push(moba_shared::sample_depressed_zones_edge_distance(elevation_zones, x, z));
            }
            grid_heights.push(moba_shared::canyon_sample_height(canyon, x, z));
        }
    }

    let sample_ground_color = |x: f32, z: f32| -> [f32; 4] {
        let signed_side = moba_shared::canyon_river_side_signed(canyon, x, z);
        let autumn_t = ((-signed_side / biome.river_transition_width) * 0.5 + 0.5).clamp(0.0, 1.0);
        let n_scale = biome.ground_noise_scale;
        let patch_n = biome_fbm_2d(x * n_scale, z * n_scale);
        let detail_n = biome_fbm_2d(x * n_scale * 2.7 + 19.3, z * n_scale * 2.7 - 11.7);

        let lp = biome.left_ground_primary_rgb;
        let ls = biome.left_ground_secondary_rgb;
        let lh = biome.left_ground_highlight_rgb;
        let left_r = lp.0 * (1.0 - patch_n) + ls.0 * patch_n;
        let left_g = lp.1 * (1.0 - patch_n) + ls.1 * patch_n;
        let left_b = lp.2 * (1.0 - patch_n) + ls.2 * patch_n;
        let hl_w = (detail_n - 0.52).max(0.0) * 1.45;
        let left_rgb = (
            (left_r + (lh.0 - left_r) * hl_w).clamp(0.0, 1.0),
            (left_g + (lh.1 - left_g) * hl_w).clamp(0.0, 1.0),
            (left_b + (lh.2 - left_b) * hl_w).clamp(0.0, 1.0),
        );

        let rp = biome.right_ground_primary_rgb;
        let rs = biome.right_ground_secondary_rgb;
        let rh = biome.right_ground_highlight_rgb;
        let right_r = rp.0 * (1.0 - patch_n) + rs.0 * patch_n;
        let right_g = rp.1 * (1.0 - patch_n) + rs.1 * patch_n;
        let right_b = rp.2 * (1.0 - patch_n) + rs.2 * patch_n;
        let right_rgb = (
            (right_r + (rh.0 - right_r) * hl_w).clamp(0.0, 1.0),
            (right_g + (rh.1 - right_g) * hl_w).clamp(0.0, 1.0),
            (right_b + (rh.2 - right_b) * hl_w).clamp(0.0, 1.0),
        );

        Color::srgb(
            left_rgb.0 * (1.0 - autumn_t) + right_rgb.0 * autumn_t,
            left_rgb.1 * (1.0 - autumn_t) + right_rgb.1 * autumn_t,
            left_rgb.2 * (1.0 - autumn_t) + right_rgb.2 * autumn_t,
        )
        .to_linear()
        .to_f32_array()
    };

    let sample_cliff_color = |x: f32, y: f32, z: f32| -> [f32; 4] {
        let signed_side = moba_shared::canyon_river_side_signed(canyon, x, z);
        let autumn_t = ((-signed_side / biome.river_transition_width) * 0.5 + 0.5).clamp(0.0, 1.0);
        let rock_t = ((-y) / canyon.water_y.abs().max(1.0)).clamp(0.0, 1.0);
        let warm_shift = autumn_t * 0.06;
        let detail = biome_fbm_2d(x * 0.14 + y * 0.18, z * 0.14 - y * 0.12) * 0.07 - 0.035;
        Color::srgb(
            (0.39 - 0.15 * rock_t + warm_shift + detail).clamp(0.0, 1.0),
            (0.36 - 0.11 * rock_t - warm_shift * 0.25 + detail).clamp(0.0, 1.0),
            (0.31 - 0.06 * rock_t - warm_shift * 0.5 + detail).clamp(0.0, 1.0),
        )
        .to_linear()
        .to_f32_array()
    };

    let bed_color = Color::srgb(0.14, 0.26, 0.24).to_linear().to_f32_array();
    let sample_bed_y = |x: f32, z: f32| -> f32 {
        let bed_ripple = 0.25 * (x * 0.22).sin() * (z * 0.22).cos();
        canyon.floor_depth + bed_ripple
    };

    // یافتن نقطه دقیق منحنی صفر (canyon_edge_distance == 0.0) روی هر یال با ۴ مرحله Bisection
    let find_exact_contour_point = |a: Vec2, da: f32, b: Vec2, db: f32| -> Vec2 {
        let mut lo_p = a;
        let mut hi_p = b;
        let mut lo_d = da;
        let hi_d = db;
        // گام اول: درون‌یابی خطی
        let denom = hi_d - lo_d;
        let t0 = if denom.abs() > 1e-6 {
            (-lo_d / denom).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let mut mid_p = lo_p.lerp(hi_p, t0);
        for _ in 0..4 {
            let md = moba_shared::canyon_edge_distance(canyon, mid_p.x, mid_p.y);
            if (lo_d <= 0.0) == (md <= 0.0) {
                lo_p = mid_p;
                lo_d = md;
            } else {
                hi_p = mid_p;
                let _ = md;
            }
            mid_p = (lo_p + hi_p) * 0.5;
        }
        mid_p
    };

    // محاسبه نرمال نرم و پیوسته دیواره دره رو به داخل رودخانه (بدون شکستگی پله‌ای)
    let sample_cliff_normal = |x: f32, z: f32| -> [f32; 3] {
        let g_eps = 0.40_f32;
        let gx = moba_shared::canyon_edge_distance(canyon, x + g_eps, z)
            - moba_shared::canyon_edge_distance(canyon, x - g_eps, z);
        let gz = moba_shared::canyon_edge_distance(canyon, x, z + g_eps)
            - moba_shared::canyon_edge_distance(canyon, x, z - g_eps);
        let n = Vec3::new(gx, 0.14, gz).normalize_or_zero();
        if n == Vec3::ZERO {
            [0.0, 1.0, 0.0]
        } else {
            [n.x, n.y, n.z]
        }
    };

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(v_count * 2);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(v_count * 2);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(v_count * 2);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(v_count * 2);
    let mut indices: Vec<u32> = Vec::with_capacity(nx * nz * 8);

    let push_vert = |positions: &mut Vec<[f32; 3]>,
                     normals: &mut Vec<[f32; 3]>,
                     uvs: &mut Vec<[f32; 2]>,
                     colors: &mut Vec<[f32; 4]>,
                     pos: [f32; 3],
                     norm: [f32; 3],
                     col: [f32; 4]|
     -> u32 {
        let idx = positions.len() as u32;
        positions.push(pos);
        normals.push(norm);
        let u = ((pos[0] - min_x) / (max_x - min_x)).clamp(0.0, 1.0);
        let v = ((pos[2] - min_z) / (max_z - min_z)).clamp(0.0, 1.0);
        uvs.push([u, v]);
        colors.push(col);
        idx
    };

    // مثلث‌بندی دقیق یک سلول مرزی با Marching Squares (برش دقیق منحنی لبه دره + ساخت دیواره منحنی صاف)
    let emit_cell_exact = |positions: &mut Vec<[f32; 3]>,
                           normals: &mut Vec<[f32; 3]>,
                           uvs: &mut Vec<[f32; 2]>,
                           colors: &mut Vec<[f32; 4]>,
                           indices: &mut Vec<u32>,
                           x0: f32,
                           z0: f32,
                           x1: f32,
                           z1: f32| {
        // ترتیب CCW از دید بالا (+Y): (x0,z0) -> (x0,z1) -> (x1,z1) -> (x1,z0)
        let c = [
            Vec2::new(x0, z0),
            Vec2::new(x0, z1),
            Vec2::new(x1, z1),
            Vec2::new(x1, z0),
        ];
        let d = [
            moba_shared::canyon_edge_distance(canyon, c[0].x, c[0].y),
            moba_shared::canyon_edge_distance(canyon, c[1].x, c[1].y),
            moba_shared::canyon_edge_distance(canyon, c[2].x, c[2].y),
            moba_shared::canyon_edge_distance(canyon, c[3].x, c[3].y),
        ];
        let inside = [d[0] > 0.0, d[1] > 0.0, d[2] > 0.0, d[3] > 0.0];
        let in_count = inside.iter().filter(|&&b| b).count();

        if in_count == 0 {
            // سلول کاملاً روی فلات بالا (y = 0)
            let v0 = push_vert(positions, normals, uvs, colors, [c[0].x, 0.0, c[0].y], [0.0, 1.0, 0.0], sample_ground_color(c[0].x, c[0].y));
            let v1 = push_vert(positions, normals, uvs, colors, [c[1].x, 0.0, c[1].y], [0.0, 1.0, 0.0], sample_ground_color(c[1].x, c[1].y));
            let v2 = push_vert(positions, normals, uvs, colors, [c[2].x, 0.0, c[2].y], [0.0, 1.0, 0.0], sample_ground_color(c[2].x, c[2].y));
            let v3 = push_vert(positions, normals, uvs, colors, [c[3].x, 0.0, c[3].y], [0.0, 1.0, 0.0], sample_ground_color(c[3].x, c[3].y));
            indices.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
            return;
        }
        if in_count == 4 {
            // سلول کاملاً در بستر دره
            let v0 = push_vert(positions, normals, uvs, colors, [c[0].x, sample_bed_y(c[0].x, c[0].y), c[0].y], [0.0, 1.0, 0.0], bed_color);
            let v1 = push_vert(positions, normals, uvs, colors, [c[1].x, sample_bed_y(c[1].x, c[1].y), c[1].y], [0.0, 1.0, 0.0], bed_color);
            let v2 = push_vert(positions, normals, uvs, colors, [c[2].x, sample_bed_y(c[2].x, c[2].y), c[2].y], [0.0, 1.0, 0.0], bed_color);
            let v3 = push_vert(positions, normals, uvs, colors, [c[3].x, sample_bed_y(c[3].x, c[3].y), c[3].y], [0.0, 1.0, 0.0], bed_color);
            indices.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
            return;
        }

        // جمع‌آوری چندضلعی بیرون (فلات) و درون (بستر دره) و نقاط عبور دقیق منحنی
        let mut out_poly: Vec<Vec2> = Vec::with_capacity(6);
        let mut in_poly: Vec<Vec2> = Vec::with_capacity(6);
        let mut crossings: Vec<Vec2> = Vec::with_capacity(4);

        for i in 0..4 {
            let j = (i + 1) % 4;
            if !inside[i] {
                out_poly.push(c[i]);
            } else {
                in_poly.push(c[i]);
            }
            if inside[i] != inside[j] {
                let cp = find_exact_contour_point(c[i], d[i], c[j], d[j]);
                out_poly.push(cp);
                in_poly.push(cp);
                crossings.push(cp);
            }
        }


        // ۱. مثلث‌بندی بخش فلات بالای سلول (دقیقاً بریده‌شده روی منحنی گرد لبه دره)
        if out_poly.len() >= 3 {
            let mut ov: Vec<u32> = Vec::with_capacity(out_poly.len());
            for p in &out_poly {
                ov.push(push_vert(
                    positions,
                    normals,
                    uvs,
                    colors,
                    [p.x, 0.0, p.y],
                    [0.0, 1.0, 0.0],
                    sample_ground_color(p.x, p.y),
                ));
            }
            for k in 1..(ov.len() - 1) {
                indices.extend_from_slice(&[ov[0], ov[k], ov[k + 1]]);
            }
        }

        // ۲. مثلث‌بندی بخش بستر رودخانه سلول
        if in_poly.len() >= 3 {
            let mut iv: Vec<u32> = Vec::with_capacity(in_poly.len());
            for p in &in_poly {
                iv.push(push_vert(
                    positions,
                    normals,
                    uvs,
                    colors,
                    [p.x, sample_bed_y(p.x, p.y), p.y],
                    [0.0, 1.0, 0.0],
                    bed_color,
                ));
            }
            for k in 1..(iv.len() - 1) {
                indices.extend_from_slice(&[iv[0], iv[k], iv[k + 1]]);
            }
        }

        // ۳. ساخت دیواره عمودی صاف و منحنی دقیقاً منطبق بر منحنی فیزیکی لبه دره (بدون هیچ پله‌پله شدن)
        if crossings.len() >= 2 {
            let mut pa = crossings[0];
            let mut pb = crossings[1];
            let mid = (pa + pb) * 0.5;
            let mid_n = Vec3::from_array(sample_cliff_normal(mid.x, mid.y));
            let top_a = Vec3::new(pa.x, 0.0, pa.y);
            let top_b = Vec3::new(pb.x, 0.0, pb.y);
            let bot_a = Vec3::new(pa.x, sample_bed_y(pa.x, pa.y), pa.y);
            // اطمینان قطعی از جهت روبه‌داخل رودخانه (CCW) تا هیچ دیواره‌ای پشت‌ورو نشود
            if (bot_a - top_a).cross(top_b - top_a).dot(mid_n) < 0.0 {
                std::mem::swap(&mut pa, &mut pb);
            }

            let na = sample_cliff_normal(pa.x, pa.y);
            let nb = sample_cliff_normal(pb.x, pb.y);
            let y_mid = canyon.water_y.clamp(canyon.floor_depth + 1.0, -1.0);
            let y_ba = sample_bed_y(pa.x, pa.y);
            let y_bb = sample_bed_y(pb.x, pb.y);

            // دو نوار عمودی (بالای آب + زیر آب) برای سایه‌زنی و گرادیان سنگی طبیعی
            let ta = push_vert(positions, normals, uvs, colors, [pa.x, 0.0, pa.y], na, sample_cliff_color(pa.x, 0.0, pa.y));
            let tb = push_vert(positions, normals, uvs, colors, [pb.x, 0.0, pb.y], nb, sample_cliff_color(pb.x, 0.0, pb.y));
            let ma = push_vert(positions, normals, uvs, colors, [pa.x, y_mid, pa.y], na, sample_cliff_color(pa.x, y_mid, pa.y));
            let mb = push_vert(positions, normals, uvs, colors, [pb.x, y_mid, pb.y], nb, sample_cliff_color(pb.x, y_mid, pb.y));
            let ba = push_vert(positions, normals, uvs, colors, [pa.x, y_ba, pa.y], na, bed_color);
            let bb = push_vert(positions, normals, uvs, colors, [pb.x, y_bb, pb.y], nb, bed_color);

            indices.extend_from_slice(&[ta, ma, tb, tb, ma, mb]);
            indices.extend_from_slice(&[ma, ba, mb, mb, ba, bb]);
        }
    };

    // برش دقیق سلول‌های مرزی مناطق گود سفارشی (elevation < -0.05) از سطح زمین y=0
    let emit_depressed_cutout_cell = |positions: &mut Vec<[f32; 3]>,
                                      normals: &mut Vec<[f32; 3]>,
                                      uvs: &mut Vec<[f32; 2]>,
                                      colors: &mut Vec<[f32; 4]>,
                                      indices: &mut Vec<u32>,
                                      x0: f32,
                                      z0: f32,
                                      x1: f32,
                                      z1: f32| {
        let c = [
            Vec2::new(x0, z0),
            Vec2::new(x0, z1),
            Vec2::new(x1, z1),
            Vec2::new(x1, z0),
        ];
        let d = [
            moba_shared::sample_depressed_zones_edge_distance(elevation_zones, c[0].x, c[0].y),
            moba_shared::sample_depressed_zones_edge_distance(elevation_zones, c[1].x, c[1].y),
            moba_shared::sample_depressed_zones_edge_distance(elevation_zones, c[2].x, c[2].y),
            moba_shared::sample_depressed_zones_edge_distance(elevation_zones, c[3].x, c[3].y),
        ];
        let inside = [d[0] > 0.0, d[1] > 0.0, d[2] > 0.0, d[3] > 0.0];
        let in_count = inside.iter().filter(|&&b| b).count();
        if in_count == 4 {
            return;
        }
        if in_count == 0 {
            let v0 = push_vert(positions, normals, uvs, colors, [c[0].x, 0.0, c[0].y], [0.0, 1.0, 0.0], sample_ground_color(c[0].x, c[0].y));
            let v1 = push_vert(positions, normals, uvs, colors, [c[1].x, 0.0, c[1].y], [0.0, 1.0, 0.0], sample_ground_color(c[1].x, c[1].y));
            let v2 = push_vert(positions, normals, uvs, colors, [c[2].x, 0.0, c[2].y], [0.0, 1.0, 0.0], sample_ground_color(c[2].x, c[2].y));
            let v3 = push_vert(positions, normals, uvs, colors, [c[3].x, 0.0, c[3].y], [0.0, 1.0, 0.0], sample_ground_color(c[3].x, c[3].y));
            indices.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
            return;
        }
        let mut out_poly: Vec<Vec2> = Vec::with_capacity(6);
        for i in 0..4 {
            let j = (i + 1) % 4;
            if !inside[i] {
                out_poly.push(c[i]);
            }
            if inside[i] != inside[j] {
                let mut lo_p = c[i];
                let mut hi_p = c[j];
                let mut lo_d = d[i];
                let hi_d = d[j];
                let denom = hi_d - lo_d;
                let t0 = if denom.abs() > 1e-6 { (-lo_d / denom).clamp(0.0, 1.0) } else { 0.5 };
                let mut mid_p = lo_p.lerp(hi_p, t0);
                for _ in 0..4 {
                    let md = moba_shared::sample_depressed_zones_edge_distance(elevation_zones, mid_p.x, mid_p.y);
                    if (lo_d <= 0.0) == (md <= 0.0) {
                        lo_p = mid_p;
                        lo_d = md;
                    } else {
                        hi_p = mid_p;
                        let _ = md;
                    }
                    mid_p = (lo_p + hi_p) * 0.5;
                }
                out_poly.push(mid_p);
            }
        }
        if out_poly.len() >= 3 {
            let mut ov: Vec<u32> = Vec::with_capacity(out_poly.len());
            for p in &out_poly {
                ov.push(push_vert(positions, normals, uvs, colors, [p.x, 0.0, p.y], [0.0, 1.0, 0.0], sample_ground_color(p.x, p.y)));
            }
            for k in 1..(ov.len() - 1) {
                indices.extend_from_slice(&[ov[0], ov[k], ov[k + 1]]);
            }
        }
    };

    // اشتراک‌گذاری رئوس برای سلول‌های کاملاً غیرمرزی جهت سبکی حافظه + برش دقیق منحنی برای سلول‌های مرزی دره و گودی‌ها
    let mut flat_vert_map = vec![u32::MAX; v_count];
    for iz in 0..nz {
        let z0 = min_z + (iz as f32) * dz;
        let z1 = z0 + dz;
        for ix in 0..nx {
            let x0 = min_x + (ix as f32) * dx;
            let x1 = x0 + dx;
            let idx00 = iz * cols + ix;
            let idx10 = idx00 + 1;
            let idx01 = (iz + 1) * cols + ix;
            let idx11 = idx01 + 1;

            let in00 = edge_dists[idx00] > 0.0;
            let in10 = edge_dists[idx10] > 0.0;
            let in01 = edge_dists[idx01] > 0.0;
            let in11 = edge_dists[idx11] > 0.0;

            if has_depressed_zones && !in00 && !in10 && !in01 && !in11 {
                let d00 = dep_dists[idx00] > 0.0;
                let d10 = dep_dists[idx10] > 0.0;
                let d01 = dep_dists[idx01] > 0.0;
                let d11 = dep_dists[idx11] > 0.0;
                if d00 && d10 && d01 && d11 {
                    continue;
                }
                if d00 || d10 || d01 || d11 {
                    let xm = (x0 + x1) * 0.5;
                    let zm = (z0 + z1) * 0.5;
                    emit_depressed_cutout_cell(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, x0, z0, xm, zm);
                    emit_depressed_cutout_cell(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, xm, z0, x1, zm);
                    emit_depressed_cutout_cell(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, x0, zm, xm, z1);
                    emit_depressed_cutout_cell(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, xm, zm, x1, z1);
                    continue;
                }
            }

            if in00 == in10 && in10 == in01 && in01 == in11 {
                // سلول همگن (کاملاً فلات یا کاملاً کف رودخانه) -> اشتراک رئوس سریع
                for &vidx in &[idx00, idx10, idx01, idx11] {
                    if flat_vert_map[vidx] == u32::MAX {
                        let vx = min_x + ((vidx % cols) as f32) * dx;
                        let vz = min_z + ((vidx / cols) as f32) * dz;
                        let vy = grid_heights[vidx];
                        let col = if edge_dists[vidx] > 0.0 {
                            bed_color
                        } else {
                            sample_ground_color(vx, vz)
                        };
                        flat_vert_map[vidx] = push_vert(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            [vx, vy, vz],
                            [0.0, 1.0, 0.0],
                            col,
                        );
                    }
                }
                let v00 = flat_vert_map[idx00];
                let v10 = flat_vert_map[idx10];
                let v01 = flat_vert_map[idx01];
                let v11 = flat_vert_map[idx11];
                indices.extend_from_slice(&[v00, v01, v10, v10, v01, v11]);
            } else {
                // سلول مرزی لبه دره: زیرتقسیم ۲×۲ برای منحنی کاملاً گرد و یکدست و رفع کامل حالت زینی
                let xm = (x0 + x1) * 0.5;
                let zm = (z0 + z1) * 0.5;
                emit_cell_exact(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, x0, z0, xm, zm);
                emit_cell_exact(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, xm, z0, x1, zm);
                emit_cell_exact(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, x0, zm, xm, z1);
                emit_cell_exact(&mut positions, &mut normals, &mut uvs, &mut colors, &mut indices, xm, zm, x1, z1);
            }
        }
    }

    let mut terrain_mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    terrain_mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    terrain_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    terrain_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    terrain_mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    terrain_mesh.insert_indices(Indices::U32(indices));

    let water_y = canyon.water_y;
    let mut w_positions: Vec<[f32; 3]> = Vec::new();
    let mut w_normals: Vec<[f32; 3]> = Vec::new();
    let mut w_uvs: Vec<[f32; 2]> = Vec::new();
    let mut w_indices: Vec<u32> = Vec::new();
    let mut w_vert_map = vec![u32::MAX; v_count];

    for iz in 0..nz {
        for ix in 0..nx {
            let idx00 = iz * cols + ix;
            let idx10 = idx00 + 1;
            let idx01 = (iz + 1) * cols + ix;
            let idx11 = idx01 + 1;
            let min_h = grid_heights[idx00]
                .min(grid_heights[idx10])
                .min(grid_heights[idx01])
                .min(grid_heights[idx11]);
            if min_h >= water_y + 0.40 {
                continue;
            }
            for &vidx in &[idx00, idx10, idx01, idx11] {
                if w_vert_map[vidx] == u32::MAX {
                    let vx = min_x + ((vidx % cols) as f32) * dx;
                    let vz = min_z + ((vidx / cols) as f32) * dz;
                    let depth_norm = (moba_shared::canyon_edge_distance(canyon, vx, vz) / 10.0).clamp(0.0, 1.0);
                    w_vert_map[vidx] = w_positions.len() as u32;
                    w_positions.push([vx, water_y, vz]);
                    w_normals.push([0.0, 1.0, 0.0]);
                    w_uvs.push([depth_norm, 0.0]);
                }
            }
            let w00 = w_vert_map[idx00];
            let w10 = w_vert_map[idx10];
            let w01 = w_vert_map[idx01];
            let w11 = w_vert_map[idx11];
            w_indices.extend_from_slice(&[w00, w01, w10, w10, w01, w11]);
        }
    }

    let mut river_mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    river_mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, w_positions);
    river_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, w_normals);
    river_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, w_uvs);
    river_mesh.insert_indices(Indices::U32(w_indices));

    (terrain_mesh, river_mesh)
}

/// ساخت مش سه‌بعدی منحنی و طبیعی برای آبشار (دارای قوس ریزش از لبه کوه و موج‌دار بودن عرضی)
pub fn build_curved_waterfall_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let cols: usize = 36;
    let rows: usize = 24;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity((cols + 1) * (rows + 1) * 2);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity((cols + 1) * (rows + 1) * 2);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity((cols + 1) * (rows + 1) * 2);
    let mut indices: Vec<u32> = Vec::with_capacity(cols * rows * 12);

    for side in 0..2 {
        let base_idx = positions.len() as u32;
        let z_off = if side == 0 { 0.04 } else { -0.04 };
        let n_sign = if side == 0 { 1.0_f32 } else { -1.0_f32 };

        for iy in 0..=rows {
            let v = (iy as f32) / (rows as f32);
            let y = 0.5 - v;
            let arc_z = -0.50 + 1.05 * (1.0 - (1.0 - v).powi(2));
            let dz_dv = 2.10 * (1.0 - v);

            for ix in 0..=cols {
                let u = (ix as f32) / (cols as f32);
                let x = u - 0.5;
                let rock_wave = (0.14 * (x * 8.5).sin() + 0.07 * (x * 19.0).cos()) * (1.0 - v * 0.45);
                let z = arc_z + rock_wave + z_off;

                let n = Vec3::new(0.0, dz_dv, 1.0).normalize() * n_sign;
                positions.push([x, y, z]);
                normals.push([n.x, n.y, n.z]);
                uvs.push([u, v]);
            }
        }

        let stride = (cols + 1) as u32;
        for iy in 0..rows {
            for ix in 0..cols {
                let i00 = base_idx + (iy as u32) * stride + (ix as u32);
                let i10 = i00 + 1;
                let i01 = i00 + stride;
                let i11 = i01 + 1;
                if side == 0 {
                    indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
                } else {
                    indices.extend_from_slice(&[i00, i10, i01, i10, i11, i01]);
                }
            }
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

#[derive(ShaderType, Debug, Clone)]
pub struct WeatherShaderUniforms {
    pub color: Vec4,
    pub params: Vec4,
    pub shape: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct WeatherRainMaterial {
    #[uniform(0)]
    pub uniforms: WeatherShaderUniforms,
}

impl Material for WeatherRainMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/weather_rain.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct WeatherSnowMaterial {
    #[uniform(0)]
    pub uniforms: WeatherShaderUniforms,
}

impl Material for WeatherSnowMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/weather_snow.wesl".into()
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

#[derive(Resource, Default)]
pub struct WeatherVfxState {
    pub active_weather: Option<WeatherKind>,
    pub camera_focus: Vec3,
}

#[derive(Component)]
struct WeatherRainMesh {
    fade: f32,
}

#[derive(Component)]
struct WeatherRainGroundMesh;

fn build_weather_terrain_splash_mesh(canyon: &moba_shared::CanyonConfig) -> Mesh {
    let nx: usize = 96;
    let nz: usize = 72;
    let min_x = -160.0_f32;
    let max_x = 160.0_f32;
    let min_z = -110.0_f32;
    let max_z = 110.0_f32;
    let dx = (max_x - min_x) / (nx as f32);
    let dz = (max_z - min_z) / (nz as f32);

    let cols = nx + 1;
    let rows = nz + 1;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(cols * rows);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(cols * rows);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(cols * rows);
    let mut heights: Vec<f32> = Vec::with_capacity(cols * rows);

    for iz in 0..rows {
        let z = min_z + (iz as f32) * dz;
        for ix in 0..cols {
            let x = min_x + (ix as f32) * dx;
            let y = moba_shared::canyon_sample_height(canyon, x, z);
            heights.push(y);
            positions.push([x, y + 0.05, z]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([0.5, 0.5]);
        }
    }

    let water_cutoff = canyon.water_y + 0.18;
    let mut indices: Vec<u32> = Vec::new();
    for iz in 0..nz {
        for ix in 0..nx {
            let i00 = iz * cols + ix;
            let i10 = i00 + 1;
            let i01 = i00 + cols;
            let i11 = i01 + 1;
            if heights[i00] > water_cutoff
                && heights[i10] > water_cutoff
                && heights[i01] > water_cutoff
                && heights[i11] > water_cutoff
            {
                indices.extend_from_slice(&[
                    i00 as u32, i01 as u32, i10 as u32,
                    i10 as u32, i01 as u32, i11 as u32,
                ]);
            }
        }
    }

    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(bevy::mesh::Indices::U32(indices));
    mesh
}

#[derive(Component)]
struct WeatherSnowMesh {
    fade: f32,
}

fn build_weather_curtain_mesh(width: f32, height: f32, include_ground_splashes: bool) -> Mesh {
    // چند صفحه مورب رو به دوربین ایزومتریک (با دو رویه برای دید کامل)
    let hw = width * 0.5;
    let hh = height * 0.5;
    let offsets = [
        Vec3::new(0.0, 9.5, 4.0),
        Vec3::new(0.0, 12.5, -2.5),
    ];
    let tilt_rad: f32 = -0.58;
    let rot = Quat::from_rotation_x(tilt_rad);

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (layer_idx, off) in offsets.iter().enumerate() {
        let base = positions.len() as u32;
        let corners = [
            Vec3::new(-hw, -hh, 0.0),
            Vec3::new(hw, -hh, 0.0),
            Vec3::new(hw, hh, 0.0),
            Vec3::new(-hw, hh, 0.0),
        ];
        let u_shift = (layer_idx as f32) * 0.31;
        let layer_uvs = [
            [0.0 + u_shift, 0.0],
            [1.0 + u_shift, 0.0],
            [1.0 + u_shift, 1.0],
            [0.0 + u_shift, 1.0],
        ];
        let n = (rot * Vec3::Z).to_array();
        for i in 0..4 {
            let p = *off + rot * corners[i];
            positions.push(p.to_array());
            normals.push(n);
            uvs.push(layer_uvs[i]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    if include_ground_splashes {
        let base = positions.len() as u32;
        let gy = 0.08_f32;
        let gw = width * 0.48;
        let gd = height * 0.65;
        let g_corners = [
            [-gw, gy, -gd],
            [gw, gy, -gd],
            [gw, gy, gd],
            [-gw, gy, gd],
        ];
        let g_uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for i in 0..4 {
            positions.push(g_corners[i]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push(g_uvs[i]);
        }
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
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

fn update_weather_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    weather_state: Res<WeatherVfxState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut rain_mats: ResMut<Assets<WeatherRainMaterial>>,
    mut snow_mats: ResMut<Assets<WeatherSnowMaterial>>,
    mut rain_q: Query<(Entity, &mut WeatherRainMesh, &MeshMaterial3d<WeatherRainMaterial>, &mut Transform), (Without<WeatherSnowMesh>, Without<WeatherRainGroundMesh>)>,
    rain_ground_q: Query<Entity, (With<WeatherRainGroundMesh>, Without<WeatherRainMesh>, Without<WeatherSnowMesh>)>,
    mut snow_q: Query<(Entity, &mut WeatherSnowMesh, &MeshMaterial3d<WeatherSnowMaterial>, &mut Transform), Without<WeatherRainMesh>>,
    mut cached_rain_mesh: Local<Option<Handle<Mesh>>>,
    mut cached_rain_ground_mesh: Local<Option<Handle<Mesh>>>,
    mut cached_snow_mesh: Local<Option<Handle<Mesh>>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let w = &config.weather;
    let fade_rate = dt / w.transition_duration_secs.max(0.1);
    let focus = Vec3::new(weather_state.camera_focus.x, 0.0, weather_state.camera_focus.z);

    let want_rain = weather_state.active_weather == Some(WeatherKind::Rainy);
    if want_rain && rain_q.is_empty() {
        let mesh = cached_rain_mesh.get_or_insert_with(|| meshes.add(build_weather_curtain_mesh(54.0, 32.0, false))).clone();
        let c = w.rain_drop_color_rgba;
        let mat = rain_mats.add(WeatherRainMaterial {
            uniforms: WeatherShaderUniforms {
                color: Vec4::new(c.0, c.1, c.2, c.3),
                params: Vec4::new(t, w.rain_fall_speed, w.rain_wind_tilt, w.rain_density),
                shape: Vec4::new(w.rain_streak_width, w.rain_streak_length, 0.0, 1.37),
            },
        });
        commands.spawn((
            WeatherRainMesh { fade: 0.0 },
            Mesh3d(mesh),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(focus),
            NotShadowCaster,
        ));
        if rain_ground_q.is_empty() {
            let g_mesh = cached_rain_ground_mesh.get_or_insert_with(|| meshes.add(build_weather_terrain_splash_mesh(&config.map.canyon))).clone();
            commands.spawn((
                WeatherRainGroundMesh,
                Mesh3d(g_mesh),
                MeshMaterial3d(mat),
                Transform::IDENTITY,
                NotShadowCaster,
            ));
        }
    }
    for (ent, mut rm, mat_h, mut tf) in &mut rain_q {
        tf.translation = focus;
        if want_rain {
            rm.fade = (rm.fade + fade_rate).min(1.0);
        } else {
            rm.fade = (rm.fade - fade_rate).max(0.0);
            if rm.fade <= 0.001 {
                safe_despawn(&mut commands, ent);
                for ge in &rain_ground_q {
                    safe_despawn(&mut commands, ge);
                }
                continue;
            }
        }
        if let Some(mut mat) = rain_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.shape.z = rm.fade;
        }
    }

    let want_snow = weather_state.active_weather == Some(WeatherKind::Snowy);
    if want_snow && snow_q.is_empty() {
        let mesh = cached_snow_mesh.get_or_insert_with(|| meshes.add(build_weather_curtain_mesh(56.0, 32.0, false))).clone();
        let c = w.snow_flake_color_rgba;
        let mat = snow_mats.add(WeatherSnowMaterial {
            uniforms: WeatherShaderUniforms {
                color: Vec4::new(c.0, c.1, c.2, c.3),
                params: Vec4::new(t, w.snow_fall_speed, w.snow_sway_amp, w.snow_density),
                shape: Vec4::new(w.snow_flake_size, w.snow_flake_softness, 0.0, 2.71),
            },
        });
        commands.spawn((
            WeatherSnowMesh { fade: 0.0 },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_translation(focus),
            NotShadowCaster,
        ));
    }
    for (ent, mut sm, mat_h, mut tf) in &mut snow_q {
        tf.translation = focus;
        if want_snow {
            sm.fade = (sm.fade + fade_rate).min(1.0);
        } else {
            sm.fade = (sm.fade - fade_rate).max(0.0);
            if sm.fade <= 0.001 {
                safe_despawn(&mut commands, ent);
                continue;
            }
        }
        if let Some(mut mat) = snow_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.shape.z = sm.fade;
        }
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
// =============================================================================
// سیستم افکت‌های سه‌بعدی WESL برای تمام آیتم‌های تاکتیکی (vfx_tactical_aura.wesl)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct TacticalAuraUniforms {
    pub primary_color: Vec4,
    pub secondary_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TacticalAuraMaterial {
    #[uniform(0)]
    pub uniforms: TacticalAuraUniforms,
}

impl Material for TacticalAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_tactical_aura.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Clone, Debug)]
pub struct HeroTacticalAuraSnapshot {
    pub slot_index: usize,
    pub pos: Vec3,
    pub hero_scale: f32,
    pub is_dead: bool,
    pub is_reflect_armor_active: bool,
    pub is_bullet_immune: bool,
    pub is_cryo_debuffed: bool,
    pub is_null_muted: bool,
    pub is_sonar_revealed: bool,
    pub is_target_tracked: bool,
    pub is_aim_hacked: bool,
    pub is_nearsighted: bool,
    pub canopy_camo_frac: f32,
    pub splinter_slow_frac: f32,
    pub polarity_sign: i8,
    pub polarity_frac: f32,
    pub vision_steal_debuff_stacks: u32,
    pub vision_steal_buff_stacks: u32,
    pub blast_mark_stacks: u32,
    pub pistol_slow_stacks: u32,
    pub static_conduit_stacks: u32,
    pub cauterize_stacks: u32,
    pub momentum_buff_stacks: u32,
    pub magnetic_lock_stacks: u32,
    pub magnetic_owned_max_stacks: u32,
    pub tremor_stacks: u32,
    pub muzzle_pos: Vec3,
}

#[derive(Resource, Default)]
pub struct TacticalAuraSyncState {
    pub heroes: Vec<HeroTacticalAuraSnapshot>,
    pub pending_reflect_pulses: Vec<usize>,
    pub pending_lifesteal_heals: Vec<Vec3>,
    pub pending_tactical_pulses: Vec<(Vec3, f32, (f32, f32, f32))>,
    pub polarity_creeps: Vec<(u64, Vec3, i8, f32)>,
}

#[derive(Component)]
struct HeroPersistentAuraVfx {
    slot_index: usize,
    kind: u8, // 0=ReflectDome, 1=PhaseDome, 3=CryoRing, 4=NullRing, 5=SonarRing
    hit_pulse: f32,
}

#[derive(Component)]
struct TransientTacticalAuraVfx {
    elapsed: f32,
    duration: f32,
    mode: f32,
    start_scale: f32,
    end_scale: f32,
    rise_speed: f32,
}

#[allow(clippy::too_many_arguments)]
fn update_tactical_auras_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut aura_mats: ResMut<Assets<TacticalAuraMaterial>>,
    mut sync: ResMut<TacticalAuraSyncState>,
    mut persistent_q: Query<
        (
            Entity,
            &mut HeroPersistentAuraVfx,
            &mut Transform,
            &MeshMaterial3d<TacticalAuraMaterial>,
        ),
        Without<TransientTacticalAuraVfx>,
    >,
    mut transient_q: Query<
        (
            Entity,
            &mut TransientTacticalAuraVfx,
            &mut Transform,
            &MeshMaterial3d<TacticalAuraMaterial>,
        ),
        Without<HeroPersistentAuraVfx>,
    >,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();

    // ۱. اعمال پمپاژ لحظه‌ای شیلد مغناطیسی Aegis Mirror هنگام برخورد تیر
    let reflect_pulses: Vec<usize> = sync.pending_reflect_pulses.drain(..).collect();
    for (_, mut aura, _, _) in &mut persistent_q {
        if aura.kind == 0 && reflect_pulses.contains(&aura.slot_index) {
            aura.hit_pulse = 1.0;
        }
    }

    // ۲. افکت سبز صعودی Lifesteal (مشابه Dota 2)
    let heal_positions: Vec<Vec3> = sync.pending_lifesteal_heals.drain(..).collect();
    for pos in heal_positions {
        let mesh = meshes.add(Cylinder::new(0.68, 1.75));
        let mat = aura_mats.add(TacticalAuraMaterial {
            uniforms: TacticalAuraUniforms {
                primary_color: Vec4::new(0.14, 0.96, 0.36, 1.0),
                secondary_color: Vec4::new(0.68, 1.0, 0.72, 1.0),
                params: Vec4::new(t, 1.0, 0.0, 2.0),
            },
        });
        commands.spawn((
            TransientTacticalAuraVfx {
                elapsed: 0.0,
                duration: 0.52,
                mode: 2.0,
                start_scale: 0.92,
                end_scale: 1.18,
                rise_speed: 0.75,
            },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_translation(pos + Vec3::Y * 0.95),
            NotShadowCaster,
        ));
    }

    // ۳. موج‌های انفجاری WESL برای NullPulse / SonarReveal / KineticDash
    let pulse_events: Vec<(Vec3, f32, (f32, f32, f32))> =
        sync.pending_tactical_pulses.drain(..).collect();
    for (pos, radius, col) in pulse_events {
        let mesh = meshes.add(Plane3d::default().mesh().size(2.0, 2.0));
        let mat = aura_mats.add(TacticalAuraMaterial {
            uniforms: TacticalAuraUniforms {
                primary_color: Vec4::new(col.0, col.1, col.2, 1.0),
                secondary_color: Vec4::new(1.0, 1.0, 1.0, 1.0),
                params: Vec4::new(t, 1.0, 0.0, 6.0),
            },
        });
        commands.spawn((
            TransientTacticalAuraVfx {
                elapsed: 0.0,
                duration: 0.58,
                mode: 6.0,
                start_scale: 0.8,
                end_scale: radius.max(2.0),
                rise_speed: 0.0,
            },
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::from_translation(pos + Vec3::Y * 0.14),
            NotShadowCaster,
        ));
    }

    // ۴. همگام‌سازی شیلدها و حلقه‌های پایدار روی تمام هیروها (لوکال و ریموت)
    let mut existing_keys: Vec<(usize, u8)> = Vec::new();
    for (ent, mut aura, mut tf, mat_h) in &mut persistent_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == aura.slot_index);
        let still_active = hero_opt.is_some_and(|h| {
            !h.is_dead
                && match aura.kind {
                    0 => h.is_reflect_armor_active,
                    1 => h.is_bullet_immune,
                    3 => h.is_cryo_debuffed,
                    4 => h.is_null_muted,
                    5 => h.is_sonar_revealed,
                    _ => false,
                }
        });
        if !still_active {
            safe_despawn(&mut commands, ent);
            continue;
        }
        existing_keys.push((aura.slot_index, aura.kind));
        let Some(hero) = hero_opt else { continue; };
        let hpos = hero.pos;
        aura.hit_pulse = (aura.hit_pulse - dt * 5.8).max(0.0);

        match aura.kind {
            0 => {
                // شیلد مغناطیسی Aegis Mirror + پمپاژ لحظه‌ای هنگام برخورد تیر
                let pump = 1.0 + aura.hit_pulse * 0.24;
                tf.translation = hpos + Vec3::Y * 1.05;
                tf.scale = Vec3::splat(pump);
                tf.rotation = Quat::from_rotation_y(t * 1.4);
            }
            1 => {
                // گنبد طلایی Quantum Phase Shield
                tf.translation = hpos + Vec3::Y * 1.05;
                tf.scale = Vec3::splat(1.0 + (t * 4.5).sin() * 0.025);
                tf.rotation = Quat::from_rotation_y(-t * 1.1);
            }
            3 => {
                tf.translation = hpos + Vec3::Y * 0.10;
            }
            4 => {
                tf.translation = hpos + Vec3::Y * 1.15;
            }
            5 => {
                tf.translation = hpos + Vec3::Y * 0.14;
            }
            _ => {}
        }

        if let Some(mut mat) = aura_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.y = 1.0;
            mat.uniforms.params.z = aura.hit_pulse;
        }
    }

    for h in &sync.heroes {
        if h.is_dead {
            continue;
        }
        let specs: [(u8, bool, Vec4, Vec4, Vec3, bool); 5] = [
            (
                0,
                h.is_reflect_armor_active,
                Vec4::new(1.0, 0.44, 0.12, 1.0),
                Vec4::new(1.0, 0.88, 0.48, 1.0),
                Vec3::Y * 1.05,
                true,
            ),
            (
                1,
                h.is_bullet_immune,
                Vec4::new(1.0, 0.86, 0.24, 1.0),
                Vec4::new(1.0, 0.99, 0.88, 1.0),
                Vec3::Y * 1.05,
                true,
            ),
            (
                3,
                h.is_cryo_debuffed,
                Vec4::new(0.22, 0.84, 1.0, 1.0),
                Vec4::new(0.82, 0.98, 1.0, 1.0),
                Vec3::Y * 0.10,
                false,
            ),
            (
                4,
                h.is_null_muted,
                Vec4::new(0.96, 0.22, 0.88, 1.0),
                Vec4::new(1.0, 0.72, 0.98, 1.0),
                Vec3::Y * 1.15,
                false,
            ),
            (
                5,
                h.is_sonar_revealed,
                Vec4::new(1.0, 0.80, 0.20, 1.0),
                Vec4::new(1.0, 0.96, 0.72, 1.0),
                Vec3::Y * 0.14,
                false,
            ),
        ];

        for (kind, active, c1, c2, offset, is_sphere) in specs {
            if !active || existing_keys.contains(&(h.slot_index, kind)) {
                continue;
            }
            let mesh = if is_sphere {
                let rad = if kind == 1 { 1.24 } else { 1.16 };
                meshes.add(Sphere::new(rad).mesh().uv(24, 14))
            } else {
                meshes.add(Plane3d::default().mesh().size(2.15, 2.15))
            };
            let mat = aura_mats.add(TacticalAuraMaterial {
                uniforms: TacticalAuraUniforms {
                    primary_color: c1,
                    secondary_color: c2,
                    params: Vec4::new(t, 1.0, 0.0, kind as f32),
                },
            });
            commands.spawn((
                HeroPersistentAuraVfx {
                    slot_index: h.slot_index,
                    kind,
                    hit_pulse: 0.0,
                },
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + offset),
                NotShadowCaster,
            ));
        }
    }

    // ۵. به‌روزرسانی عمر افکت‌های گذرا (لایف‌استیل سبز و موج‌های EMP/Sonar)
    for (ent, mut tr, mut tf, mat_h) in &mut transient_q {
        tr.elapsed += dt;
        let frac = (tr.elapsed / tr.duration.max(0.01)).clamp(0.0, 1.0);
        if frac >= 1.0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let fade = 1.0 - frac;
        let cur_scale = tr.start_scale + (tr.end_scale - tr.start_scale) * frac;
        if tr.mode > 5.5 {
            tf.scale = Vec3::new(cur_scale, 1.0, cur_scale);
        } else {
            tf.scale = Vec3::splat(cur_scale);
            tf.translation.y += tr.rise_speed * dt;
        }
        if let Some(mut mat) = aura_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.y = fade;
        }
    }
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای ویژگی Target Tracker پیستول هیروی اول
// (دایره قرمز چشمک‌زن زیر پا + فلش قرمز بالا و پایین‌رونده بالای سر + خط دود خاکستری هنگام حرکت)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct TargetTrackerUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub mode_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TargetTrackerMaterial {
    #[uniform(0)]
    pub uniforms: TargetTrackerUniforms,
}

impl Material for TargetTrackerMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_target_tracker.wesl".into()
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
struct TargetTrackerVfxEntity {
    slot_index: usize,
    /// 0 = دایره قرمز چشمک‌زن زیر پا، 1 = فلش قرمز بالای سر
    part: u8,
}

#[derive(Resource, Default)]
struct TargetTrackerSmokeTrailState {
    last_emit_pos: std::collections::HashMap<usize, Vec3>,
}

#[allow(clippy::too_many_arguments)]
fn update_target_tracker_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut smoke_state: ResMut<TargetTrackerSmokeTrailState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut tracker_mats: ResMut<Assets<TargetTrackerMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut tracker_q: Query<(
        Entity,
        &TargetTrackerVfxEntity,
        &mut Transform,
        &MeshMaterial3d<TargetTrackerMaterial>,
    )>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let t = time.elapsed_secs();
    let cfg = &config.fx.target_tracker_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    // ۱. همگام‌سازی و حذف افکت‌های دایره زیر پا و فلش بالای سر برای هیروهای Track شده
    let mut existing_keys: Vec<(usize, u8)> = Vec::new();
    for (ent, vfx, mut tf, mat_h) in &mut tracker_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let still_active = hero_opt.is_some_and(|h| !h.is_dead && h.is_target_tracked);
        if !still_active {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_keys.push((vfx.slot_index, vfx.part));

        if vfx.part == 0 {
            tf.translation = h.pos + Vec3::Y * cfg.foot_ring_y_offset;
            tf.rotation = Quat::IDENTITY;
            if let Some(mut mat) = tracker_mats.get_mut(&mat_h.0) {
                mat.uniforms.params.x = t;
            }
        } else {
            let bob = (t * cfg.arrow_bob_speed).sin() * cfg.arrow_bob_amplitude;
            let arrow_y = cfg.arrow_base_height * h.hero_scale + bob;
            let arrow_pos = h.pos + Vec3::Y * arrow_y;
            tf.translation = arrow_pos;
            if let Some(cr) = cam_rot {
                // بیلبورد سه‌بعدی کامل رو به صفحه دوربین ایزومتریک
                tf.rotation = cr;
            }
            if let Some(mut mat) = tracker_mats.get_mut(&mat_h.0) {
                mat.uniforms.params.x = t;
            }
        }
    }

    // ۲. ساخت دایره قرمز زیر پا و فلش قرمز بالای سر برای اهداف Track شده جدید
    for h in &sync.heroes {
        if h.is_dead || !h.is_target_tracked {
            smoke_state.last_emit_pos.remove(&h.slot_index);
            continue;
        }

        // پارت 0: دایره قرمز زیر پا با چشمک‌زدن آرام
        if !existing_keys.contains(&(h.slot_index, 0)) {
            let ring_mesh = meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(cfg.foot_ring_diameter, cfg.foot_ring_diameter),
            );
            let ring_mat = tracker_mats.add(TargetTrackerMaterial {
                uniforms: TargetTrackerUniforms {
                    core_color: Vec4::new(
                        cfg.foot_ring_core_rgb.0,
                        cfg.foot_ring_core_rgb.1,
                        cfg.foot_ring_core_rgb.2,
                        cfg.foot_ring_bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.foot_ring_edge_rgb.0,
                        cfg.foot_ring_edge_rgb.1,
                        cfg.foot_ring_edge_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(
                        t,
                        cfg.foot_ring_pulse_speed,
                        cfg.foot_ring_min_alpha,
                        cfg.foot_ring_max_alpha,
                    ),
                    mode_params: Vec4::new(0.0, 0.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                TargetTrackerVfxEntity {
                    slot_index: h.slot_index,
                    part: 0,
                },
                Mesh3d(ring_mesh),
                MeshMaterial3d(ring_mat),
                Transform::from_translation(h.pos + Vec3::Y * cfg.foot_ring_y_offset),
                NotShadowCaster,
            ));
        }

        // پارت 1: فلش قرمز رو به پایین بالای سر هدف با حرکت آرام بالا و پایین
        if !existing_keys.contains(&(h.slot_index, 1)) {
            let arrow_mesh = meshes.add(Rectangle::new(cfg.arrow_width, cfg.arrow_height));
            let arrow_mat = tracker_mats.add(TargetTrackerMaterial {
                uniforms: TargetTrackerUniforms {
                    core_color: Vec4::new(
                        cfg.arrow_core_rgb.0,
                        cfg.arrow_core_rgb.1,
                        cfg.arrow_core_rgb.2,
                        cfg.arrow_bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.arrow_edge_rgb.0,
                        cfg.arrow_edge_rgb.1,
                        cfg.arrow_edge_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(
                        t,
                        cfg.arrow_pulse_speed,
                        cfg.arrow_min_alpha,
                        cfg.arrow_max_alpha,
                    ),
                    mode_params: Vec4::new(1.0, 0.0, 0.0, 0.0),
                },
            });
            let bob = (t * cfg.arrow_bob_speed).sin() * cfg.arrow_bob_amplitude;
            let arrow_pos = h.pos + Vec3::Y * (cfg.arrow_base_height * h.hero_scale + bob);
            let mut tf = Transform::from_translation(arrow_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            commands.spawn((
                TargetTrackerVfxEntity {
                    slot_index: h.slot_index,
                    part: 1,
                },
                Mesh3d(arrow_mesh),
                MeshMaterial3d(arrow_mat),
                tf,
                NotShadowCaster,
            ));
        }

        // ۳. خط دود خاکستری با Hanabi پشت سر هدف هنگام راه‌رفتن
        match smoke_state.last_emit_pos.get(&h.slot_index).copied() {
            None => {
                smoke_state.last_emit_pos.insert(h.slot_index, h.pos);
            }
            Some(prev_pos) => {
                let delta_xz = Vec2::new(h.pos.x - prev_pos.x, h.pos.z - prev_pos.z);
                if delta_xz.length() >= cfg.smoke_trail_spawn_distance {
                    let move_dir = Vec3::new(delta_xz.x, 0.0, delta_xz.y).normalize_or_zero();
                    let spawn_pos = h.pos
                        - move_dir * cfg.smoke_trail_spawn_radius
                        + Vec3::Y * cfg.smoke_trail_y_offset;
                    commands.spawn((
                        ParticleEffect::new(hanabi.target_tracker_smoke.clone()),
                        Transform::from_translation(spawn_pos),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(
                                cfg.smoke_trail_lifetime_max_secs
                                    + cfg.smoke_trail_despawn_margin_secs,
                                TimerMode::Once,
                            ),
                        },
                    ));
                    smoke_state.last_emit_pos.insert(h.slot_index, h.pos);
                }
            }
        }
    }

    // پاکسازی اسلات‌هایی که دیگر در لیست هیروهای همگام‌سازی‌شده نیستند
    smoke_state
        .last_emit_pos
        .retain(|slot, _| sync.heroes.iter().any(|h| h.slot_index == *slot && !h.is_dead && h.is_target_tracked));
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای ویژگی Vision Steal پیستول هیروی دوم (hero_frost_sniper)
// (آیکون چشم قرمز خط‌خورده چشمک‌زن روی حریف + آیکون چشم سبز روی خود هیرو + عدد استک + لرزش هنگام افزایش استک)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct VisionStealUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VisionStealMaterial {
    #[uniform(0)]
    pub uniforms: VisionStealUniforms,
}

impl Material for VisionStealMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_vision_steal.wesl".into()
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
struct VisionStealVfxEntity {
    slot_index: usize,
    /// false = دیباف (چشم قرمز خط‌خورده روی حریف)، true = باف (چشم سبز روی خود هیرو)
    is_buff: bool,
    last_stacks: u32,
    shake_remaining: f32,
}

#[allow(clippy::too_many_arguments)]
fn update_vision_steal_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut vision_mats: ResMut<Assets<VisionStealMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut vision_q: Query<(
        Entity,
        &mut VisionStealVfxEntity,
        &mut Transform,
        &MeshMaterial3d<VisionStealMaterial>,
    )>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.vision_steal_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    let mut existing_keys: Vec<(usize, bool)> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut vision_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| {
                if vfx.is_buff {
                    h.vision_steal_buff_stacks
                } else {
                    h.vision_steal_debuff_stacks
                }
            })
            .unwrap_or(0);

        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }

        let Some(h) = hero_opt else { continue; };
        existing_keys.push((vfx.slot_index, vfx.is_buff));

        // محاسبه ارتفاع پایه (اگر همزمان باف و دیباف روی یک هیرو باشد، با فاصله عمودی نمایش داده می‌شوند)
        let both_active = h.vision_steal_debuff_stacks > 0 && h.vision_steal_buff_stacks > 0;
        let extra_y = if both_active && vfx.is_buff {
            cfg.dual_stack_y_offset
        } else {
            0.0
        };
        let base_pos = h.pos + Vec3::Y * (cfg.base_height * h.hero_scale + extra_y);

        // تشخیص افزایش استک -> فعال‌سازی لرزش و ذرات Hanabi
        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            let burst_handle = if vfx.is_buff {
                hanabi.vision_steal_buff_burst.clone()
            } else {
                hanabi.vision_steal_debuff_burst.clone()
            };
            commands.spawn((
                ParticleEffect::new(burst_handle),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        // بیلبورد سه‌بعدی کامل رو به صفحه دوربین ایزومتریک (بدون زاویه تخت روی زمین)
        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }

        // اعمال افکت لرزش و پمپاژ مقیاس در صفحه دید دوربین همزمان روی آیکون چشم و عدد استک
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y = (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = vision_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.y = active_stacks as f32;
            mat.uniforms.state_params.z = shake_frac;
        }
    }

    // ساخت بیلبوردهای جدید برای هیروهایی که به‌تازگی استک Vision Steal گرفته‌اند
    for h in &sync.heroes {
        if h.is_dead {
            continue;
        }
        let both_active = h.vision_steal_debuff_stacks > 0 && h.vision_steal_buff_stacks > 0;
        let entries = [
            (false, h.vision_steal_debuff_stacks),
            (true, h.vision_steal_buff_stacks),
        ];

        for (is_buff, stacks) in entries {
            if stacks == 0 || existing_keys.contains(&(h.slot_index, is_buff)) {
                continue;
            }
            let extra_y = if both_active && is_buff {
                cfg.dual_stack_y_offset
            } else {
                0.0
            };
            let base_pos = h.pos + Vec3::Y * (cfg.base_height * h.hero_scale + extra_y);
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }

            let (core_rgb, edge_rgb, bloom, speed, min_a, max_a, mode_f) = if is_buff {
                (
                    cfg.buff_core_rgb,
                    cfg.buff_edge_rgb,
                    cfg.buff_bloom_intensity,
                    cfg.buff_pulse_speed,
                    cfg.buff_min_alpha,
                    cfg.buff_max_alpha,
                    1.0_f32,
                )
            } else {
                (
                    cfg.debuff_core_rgb,
                    cfg.debuff_edge_rgb,
                    cfg.debuff_bloom_intensity,
                    cfg.debuff_blink_speed,
                    cfg.debuff_min_alpha,
                    cfg.debuff_max_alpha,
                    0.0_f32,
                )
            };

            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = vision_mats.add(VisionStealMaterial {
                uniforms: VisionStealUniforms {
                    core_color: Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, bloom),
                    edge_color: Vec4::new(edge_rgb.0, edge_rgb.1, edge_rgb.2, 1.0),
                    params: Vec4::new(t, speed, min_a, max_a),
                    state_params: Vec4::new(mode_f, stacks as f32, 1.0, 0.0),
                },
            });

            commands.spawn((
                VisionStealVfxEntity {
                    slot_index: h.slot_index,
                    is_buff,
                    last_stacks: stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));

            // جرقه اولیه Hanabi هنگام اعمال اولین استک
            let burst_handle = if is_buff {
                hanabi.vision_steal_buff_burst.clone()
            } else {
                hanabi.vision_steal_debuff_burst.clone()
            };
            commands.spawn((
                ParticleEffect::new(burst_handle),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
    }
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای ویژگی Stamina Drain پیستول هیروی سوم (hero_iron_breaker)
// (پاشش قطرات آبی درخشان در هوا با Hanabi و قطرات فیزیکی + لکه‌های پاشش آبی روی زمین)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct StaminaDrainSplatterUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct StaminaDrainSplatterMaterial {
    #[uniform(0)]
    pub uniforms: StaminaDrainSplatterUniforms,
}

impl Material for StaminaDrainSplatterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_stamina_drain_splatter.wesl".into()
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
struct StaminaDrainGroundDecal {
    timer: Timer,
    mat_handle: Handle<StaminaDrainSplatterMaterial>,
}

fn update_stamina_drain_decals_system(
    mut commands: Commands,
    time: Res<Time>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    mut mats: ResMut<Assets<StaminaDrainSplatterMaterial>>,
    mut decals: Query<(Entity, &mut StaminaDrainGroundDecal)>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }
    let dt = time.delta();
    for (ent, mut decal) in &mut decals {
        decal.timer.tick(dt);
        if decal.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        } else if let Some(mut mat) = mats.get_mut(&decal.mat_handle) {
            mat.uniforms.params.x = decal.timer.fraction();
        }
    }
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای ویژگی Blast Mark پیستول هیروی چهارم (hero_pyro_grenadier)
// (آیکون بمب شعله‌ور + عدد استک بالای سر هدف + لرزش و جرقه Hanabi در هر افزایش استک)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct BlastMarkUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BlastMarkMaterial {
    #[uniform(0)]
    pub uniforms: BlastMarkUniforms,
}

impl Material for BlastMarkMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blast_mark.wesl".into()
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
struct BlastMarkVfxEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[allow(clippy::too_many_arguments)]
fn update_blast_mark_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut blast_mats: ResMut<Assets<BlastMarkMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut blast_q: Query<(
        Entity,
        &mut BlastMarkVfxEntity,
        &mut Transform,
        &MeshMaterial3d<BlastMarkMaterial>,
    )>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.blast_mark_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    let mut existing_slots: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut blast_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.blast_mark_stacks)
            .unwrap_or(0);

        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }

        let Some(h) = hero_opt else { continue; };
        existing_slots.push(vfx.slot_index);

        // اگر همزمان آیکون Vision Steal روی هدف فعال باشد، با فاصله عمودی نمایش داده می‌شود تا روی هم نیفتند
        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        // تشخیص افزایش استک -> لرزش و انفجار جرقه آتشین Hanabi
        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.blast_mark_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }

        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = blast_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ساخت بیلبورد جدید برای اهدافی که به‌تازگی استک Blast Mark گرفته‌اند
    for h in &sync.heroes {
        if h.is_dead || h.blast_mark_stacks == 0 || existing_slots.contains(&h.slot_index) {
            continue;
        }
        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);
        let mut tf = Transform::from_translation(base_pos);
        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }

        let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
        let mat = blast_mats.add(BlastMarkMaterial {
            uniforms: BlastMarkUniforms {
                core_color: Vec4::new(
                    cfg.core_color_rgb.0,
                    cfg.core_color_rgb.1,
                    cfg.core_color_rgb.2,
                    cfg.bloom_intensity,
                ),
                edge_color: Vec4::new(
                    cfg.edge_color_rgb.0,
                    cfg.edge_color_rgb.1,
                    cfg.edge_color_rgb.2,
                    1.0,
                ),
                params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                state_params: Vec4::new(h.blast_mark_stacks as f32, 1.0, 0.0, 0.0),
            },
        });

        commands.spawn((
            BlastMarkVfxEntity {
                slot_index: h.slot_index,
                last_stacks: h.blast_mark_stacks,
                shake_remaining: cfg.shake_duration_secs,
            },
            Mesh3d(quad_mesh),
            MeshMaterial3d(mat),
            tf,
            NotShadowCaster,
        ));

        commands.spawn((
            ParticleEffect::new(hanabi.blast_mark_stack_burst.clone()),
            Transform::from_translation(base_pos),
            OneShotVfxDespawn {
                timer: Timer::from_seconds(
                    cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                    TimerMode::Once,
                ),
            },
        ));
    }
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای ویژگی Venom Slow پیستول هیروی پنجم (hero_venom_alchemist)
// (آیکون قطره سمی + فلش کندشدن سبز با عدد استک بالای نوار سلامتی + پاشش قطرات سمی از بدن + رد قطرات سبز روی زمین هنگام حرکت)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct VenomSlowUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VenomSlowMaterial {
    #[uniform(0)]
    pub uniforms: VenomSlowUniforms,
}

impl Material for VenomSlowMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_venom_slow.wesl".into()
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
pub struct VenomSlowSplatterUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct VenomSlowSplatterMaterial {
    #[uniform(0)]
    pub uniforms: VenomSlowSplatterUniforms,
}

impl Material for VenomSlowSplatterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_venom_slow_splatter.wesl".into()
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
struct VenomSlowVfxEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct VenomSlowGroundDecal {
    timer: Timer,
    mat_handle: Handle<VenomSlowSplatterMaterial>,
}

#[derive(Resource, Default)]
struct VenomSlowTrailState {
    last_trail_pos: std::collections::HashMap<usize, Vec3>,
    drip_timers: std::collections::HashMap<usize, f32>,
    rng_seed: u32,
}

#[allow(clippy::too_many_arguments)]
fn update_venom_slow_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut trail_state: ResMut<VenomSlowTrailState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<VenomSlowMaterial>>,
    mut splatter_mats: ResMut<Assets<VenomSlowSplatterMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<(
        Entity,
        &mut VenomSlowVfxEntity,
        &mut Transform,
        &MeshMaterial3d<VenomSlowMaterial>,
    )>,
    mut decal_q: Query<(Entity, &mut VenomSlowGroundDecal)>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt_dur = time.delta();
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.venom_slow_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());
    if trail_state.rng_seed == 0 {
        trail_state.rng_seed = 0x5EED_A1C7;
    }

    // ۱. به‌روزرسانی عمر لکه‌های قطرات سمی سبز روی زمین
    for (ent, mut decal) in &mut decal_q {
        decal.timer.tick(dt_dur);
        if decal.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        } else if let Some(mut mat) = splatter_mats.get_mut(&decal.mat_handle) {
            mat.uniforms.params.x = decal.timer.fraction();
            mat.uniforms.params.z = t;
        }
    }

    // ۲. به‌روزرسانی آیکون سبز سه‌بعدی و عدد استک بالای سر هدف
    let mut existing_slots: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.pistol_slow_stacks)
            .unwrap_or(0);

        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }

        let Some(h) = hero_opt else { continue; };
        existing_slots.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.venom_slow_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }

        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۳. ساخت آیکون جدید + پخش قطرات سمی از بدن هدف + رد قطرات سبز روی زمین هنگام حرکت
    for h in &sync.heroes {
        if h.is_dead || h.pistol_slow_stacks == 0 {
            trail_state.last_trail_pos.remove(&h.slot_index);
            trail_state.drip_timers.remove(&h.slot_index);
            continue;
        }

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if !existing_slots.contains(&h.slot_index) {
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(VenomSlowMaterial {
                uniforms: VenomSlowUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.pistol_slow_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                VenomSlowVfxEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.pistol_slow_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.venom_slow_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        // پاشش مداوم قطرات و ذرات سمی سبزرنگ از بدن هدف مسموم با Hanabi
        let timer_entry = trail_state.drip_timers.entry(h.slot_index).or_insert(0.0);
        *timer_entry += dt;
        if *timer_entry >= cfg.body_drip_interval_secs {
            *timer_entry = 0.0;
            commands.spawn((
                ParticleEffect::new(hanabi.venom_slow_body_drip.clone()),
                Transform::from_translation(h.pos + Vec3::Y * (cfg.body_drip_y_offset * h.hero_scale)),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.body_drip_lifetime_max_secs + cfg.body_drip_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        // هنگام راه‌رفتن هدف، قطرات سمی سبزرنگ پشت سرش روی زمین پخش می‌شوند
        match trail_state.last_trail_pos.get(&h.slot_index).copied() {
            None => {
                trail_state.last_trail_pos.insert(h.slot_index, h.pos);
            }
            Some(prev_pos) => {
                let delta_xz = Vec2::new(h.pos.x - prev_pos.x, h.pos.z - prev_pos.z);
                if delta_xz.length() >= cfg.trail_spawn_distance {
                    let move_dir = Vec3::new(delta_xz.x, 0.0, delta_xz.y).normalize_or_zero();
                    let r_ang = next_vfx_rand(&mut trail_state.rng_seed) * std::f32::consts::TAU;
                    let r_dist = next_vfx_rand(&mut trail_state.rng_seed) * cfg.trail_decal_scatter_radius;
                    let r_rot = next_vfx_rand(&mut trail_state.rng_seed) * std::f32::consts::TAU;
                    let r_scl = cfg.trail_decal_min_scale
                        + next_vfx_rand(&mut trail_state.rng_seed)
                            * (cfg.trail_decal_max_scale - cfg.trail_decal_min_scale);
                    let r_seed = next_vfx_rand(&mut trail_state.rng_seed) * 100.0;

                    let ground_y = h.pos.y.max(0.0) + cfg.trail_decal_y_offset;
                    let decal_pos = Vec3::new(
                        h.pos.x - move_dir.x * 0.25 + r_ang.cos() * r_dist,
                        ground_y,
                        h.pos.z - move_dir.z * 0.25 + r_ang.sin() * r_dist,
                    );
                    let mat_h = splatter_mats.add(VenomSlowSplatterMaterial {
                        uniforms: VenomSlowSplatterUniforms {
                            core_color: Vec4::new(
                                cfg.core_color_rgb.0,
                                cfg.core_color_rgb.1,
                                cfg.core_color_rgb.2,
                                cfg.bloom_intensity,
                            ),
                            edge_color: Vec4::new(
                                cfg.edge_color_rgb.0,
                                cfg.edge_color_rgb.1,
                                cfg.edge_color_rgb.2,
                                1.0,
                            ),
                            params: Vec4::new(0.0, r_seed, t, cfg.trail_decal_gloss_strength),
                        },
                    });
                    commands.spawn((
                        Mesh3d(hanabi.blood_decal_mesh.clone()),
                        MeshMaterial3d(mat_h.clone()),
                        Transform::from_translation(decal_pos)
                            .with_rotation(Quat::from_rotation_y(r_rot))
                            .with_scale(Vec3::new(r_scl, 1.0, r_scl)),
                        NotShadowCaster,
                        VenomSlowGroundDecal {
                            timer: Timer::from_seconds(cfg.trail_decal_lifetime_secs, TimerMode::Once),
                            mat_handle: mat_h,
                        },
                    ));

                    // پاشش همزمان ذرات سمی Hanabi در محل قدم هدف
                    commands.spawn((
                        ParticleEffect::new(hanabi.venom_slow_body_drip.clone()),
                        Transform::from_translation(decal_pos + Vec3::Y * 0.12),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(
                                cfg.body_drip_lifetime_max_secs + cfg.body_drip_despawn_margin_secs,
                                TimerMode::Once,
                            ),
                        },
                    ));

                    trail_state.last_trail_pos.insert(h.slot_index, h.pos);
                }
            }
        }
    }

    trail_state.last_trail_pos.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.pistol_slow_stacks > 0)
    });
    trail_state.drip_timers.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.pistol_slow_stacks > 0)
    });
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای هیروی برقی (hero_volt_conductor - Static Conduit)
// (آیکون برق آبی پررنگ + عدد استک با لرزش + رعد و برق نامنظم دور بدن + پاشش ذرات برق به اطراف)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct StaticConduitUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct StaticConduitMaterial {
    #[uniform(0)]
    pub uniforms: StaticConduitUniforms,
}

impl Material for StaticConduitMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_static_conduit.wesl".into()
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
pub struct ElectricShockAuraUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct ElectricShockAuraMaterial {
    #[uniform(0)]
    pub uniforms: ElectricShockAuraUniforms,
}

impl Material for ElectricShockAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_electric_shock_aura.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Component)]
struct StaticConduitIconEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct ElectricShockAuraEntity {
    slot_index: usize,
}

#[derive(Resource, Default)]
struct StaticConduitSparkState {
    spark_timers: std::collections::HashMap<usize, f32>,
}

#[allow(clippy::too_many_arguments)]
fn update_static_conduit_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut spark_state: ResMut<StaticConduitSparkState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<StaticConduitMaterial>>,
    mut aura_mats: ResMut<Assets<ElectricShockAuraMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<
        (
            Entity,
            &mut StaticConduitIconEntity,
            &mut Transform,
            &MeshMaterial3d<StaticConduitMaterial>,
        ),
        Without<ElectricShockAuraEntity>,
    >,
    mut aura_q: Query<
        (
            Entity,
            &ElectricShockAuraEntity,
            &mut Transform,
            &MeshMaterial3d<ElectricShockAuraMaterial>,
        ),
        Without<StaticConduitIconEntity>,
    >,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.static_conduit_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    // ۱. به‌روزرسانی آیکون برق آبی پررنگ + عدد استک بالای سر هدف
    let mut existing_icons: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.static_conduit_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_icons.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.static_conduit_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۲. به‌روزرسانی هاله رعد و برق نامنظم دور بدن هدف
    let mut existing_auras: Vec<usize> = Vec::new();
    for (ent, aura, mut tf, mat_h) in &mut aura_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == aura.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.static_conduit_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_auras.push(aura.slot_index);
        tf.translation = h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale);
        tf.scale = Vec3::splat(h.hero_scale);
        if let Some(mut mat) = aura_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = (active_stacks as f32 / 5.0).clamp(0.25, 1.0);
        }
    }

    // ۳. ساخت آیکون + هاله رعد و برق + پاشش مداوم ذرات برق Hanabi به اطراف بدن هدف
    for h in &sync.heroes {
        if h.is_dead || h.static_conduit_stacks == 0 {
            spark_state.spark_timers.remove(&h.slot_index);
            continue;
        }

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if !existing_icons.contains(&h.slot_index) {
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(StaticConduitMaterial {
                uniforms: StaticConduitUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.static_conduit_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                StaticConduitIconEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.static_conduit_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.static_conduit_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        if !existing_auras.contains(&h.slot_index) {
            let cyl_mesh = meshes.add(Cylinder::new(cfg.aura_radius, cfg.aura_height));
            let mat = aura_mats.add(ElectricShockAuraMaterial {
                uniforms: ElectricShockAuraUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(
                        t,
                        cfg.aura_arc_speed,
                        (h.static_conduit_stacks as f32 / 5.0).clamp(0.25, 1.0),
                        0.0,
                    ),
                },
            });
            commands.spawn((
                ElectricShockAuraEntity {
                    slot_index: h.slot_index,
                },
                Mesh3d(cyl_mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }

        // پاشش مداوم ذرات و جرقه‌های برق به اطراف بدن هدف
        let timer_entry = spark_state.spark_timers.entry(h.slot_index).or_insert(0.0);
        *timer_entry += dt;
        if *timer_entry >= cfg.body_spark_interval_secs {
            *timer_entry = 0.0;
            commands.spawn((
                ParticleEffect::new(hanabi.static_conduit_body_sparks.clone()),
                Transform::from_translation(
                    h.pos + Vec3::Y * (cfg.body_spark_y_offset * h.hero_scale),
                ),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.body_spark_lifetime_max_secs + cfg.body_spark_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
    }

    spark_state.spark_timers.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.static_conduit_stacks > 0)
    });
}

// =============================================================================
// سیستم افکت WESL + Hanabi برای هیروی آتشی (hero_blaze_pyromancer - Cauterize)
// (آیکون آتش قرمز پررنگ + عدد استک با لرزش + شعله‌های آتش دور بدن + پخش ذرات آتش به اطراف)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct BlazeBurnUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BlazeBurnMaterial {
    #[uniform(0)]
    pub uniforms: BlazeBurnUniforms,
}

impl Material for BlazeBurnMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blaze_burn.wesl".into()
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
pub struct BlazeFireAuraUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct BlazeFireAuraMaterial {
    #[uniform(0)]
    pub uniforms: BlazeFireAuraUniforms,
}

impl Material for BlazeFireAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_blaze_fire_aura.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Component)]
struct BlazeBurnIconEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct BlazeFireAuraEntity {
    slot_index: usize,
}

#[derive(Resource, Default)]
struct CauterizeSparkState {
    spark_timers: std::collections::HashMap<usize, f32>,
}

#[allow(clippy::too_many_arguments)]
fn update_cauterize_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut spark_state: ResMut<CauterizeSparkState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<BlazeBurnMaterial>>,
    mut aura_mats: ResMut<Assets<BlazeFireAuraMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<
        (
            Entity,
            &mut BlazeBurnIconEntity,
            &mut Transform,
            &MeshMaterial3d<BlazeBurnMaterial>,
        ),
        Without<BlazeFireAuraEntity>,
    >,
    mut aura_q: Query<
        (
            Entity,
            &BlazeFireAuraEntity,
            &mut Transform,
            &MeshMaterial3d<BlazeFireAuraMaterial>,
        ),
        Without<BlazeBurnIconEntity>,
    >,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.cauterize_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    // ۱. به‌روزرسانی آیکون آتش قرمز پررنگ + عدد استک بالای سر هدف
    let mut existing_icons: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.cauterize_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_icons.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.cauterize_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۲. به‌روزرسانی شعله‌های آتش دور بدن هدف
    let mut existing_auras: Vec<usize> = Vec::new();
    for (ent, aura, mut tf, mat_h) in &mut aura_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == aura.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.cauterize_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_auras.push(aura.slot_index);
        tf.translation = h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale);
        tf.scale = Vec3::splat(h.hero_scale);
        if let Some(mut mat) = aura_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = (active_stacks as f32 / 5.0).clamp(0.25, 1.0);
        }
    }

    // ۳. ساخت آیکون + شعله‌های آتش دور بدن + پخش ذرات آتش Hanabi به اطراف
    for h in &sync.heroes {
        if h.is_dead || h.cauterize_stacks == 0 {
            spark_state.spark_timers.remove(&h.slot_index);
            continue;
        }

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if !existing_icons.contains(&h.slot_index) {
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(BlazeBurnMaterial {
                uniforms: BlazeBurnUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.cauterize_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                BlazeBurnIconEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.cauterize_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.cauterize_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        if !existing_auras.contains(&h.slot_index) {
            let cyl_mesh = meshes.add(Cylinder::new(cfg.aura_radius, cfg.aura_height));
            let mat = aura_mats.add(BlazeFireAuraMaterial {
                uniforms: BlazeFireAuraUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(
                        t,
                        cfg.aura_flame_speed,
                        (h.cauterize_stacks as f32 / 5.0).clamp(0.25, 1.0),
                        0.0,
                    ),
                },
            });
            commands.spawn((
                BlazeFireAuraEntity {
                    slot_index: h.slot_index,
                },
                Mesh3d(cyl_mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }

        // پخش مداوم ذرات و اخگرهای آتش به اطراف بدن هدف
        let timer_entry = spark_state.spark_timers.entry(h.slot_index).or_insert(0.0);
        *timer_entry += dt;
        if *timer_entry >= cfg.body_spark_interval_secs {
            *timer_entry = 0.0;
            commands.spawn((
                ParticleEffect::new(hanabi.cauterize_body_sparks.clone()),
                Transform::from_translation(
                    h.pos + Vec3::Y * (cfg.body_spark_y_offset * h.hero_scale),
                ),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.body_spark_lifetime_max_secs + cfg.body_spark_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
    }

    spark_state.spark_timers.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.cauterize_stacks > 0)
    });
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای هیروی hero_razor_disc (Momentum Buff)
// (آیکون سرعت و عدد استک با لرزش + شکافته شدن باد پشت سر هنگام حرکت + گوی انرژی در حال رشد روی نوک لوله تفنگ)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct MomentumIconUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MomentumIconMaterial {
    #[uniform(0)]
    pub uniforms: MomentumIconUniforms,
}

impl Material for MomentumIconMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_momentum_icon.wesl".into()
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
pub struct MomentumWindUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MomentumWindMaterial {
    #[uniform(0)]
    pub uniforms: MomentumWindUniforms,
}

impl Material for MomentumWindMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_momentum_wind.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct MomentumOrbUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MomentumOrbMaterial {
    #[uniform(0)]
    pub uniforms: MomentumOrbUniforms,
}

impl Material for MomentumOrbMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_momentum_orb.wesl".into()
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
struct MomentumIconEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct MomentumMuzzleOrbEntity {
    slot_index: usize,
    last_stacks: u32,
    flash_remaining: f32,
}

#[derive(Component)]
struct MomentumWindWakeEntity {
    timer: Timer,
    mat_handle: Handle<MomentumWindMaterial>,
    start_scale: Vec3,
}

#[derive(Resource, Default)]
struct MomentumWindTrailState {
    last_wind_pos: std::collections::HashMap<usize, Vec3>,
}

#[allow(clippy::too_many_arguments)]
fn update_momentum_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut wind_state: ResMut<MomentumWindTrailState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<MomentumIconMaterial>>,
    mut wind_mats: ResMut<Assets<MomentumWindMaterial>>,
    mut orb_mats: ResMut<Assets<MomentumOrbMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<
        (
            Entity,
            &mut MomentumIconEntity,
            &mut Transform,
            &MeshMaterial3d<MomentumIconMaterial>,
        ),
        (Without<MomentumMuzzleOrbEntity>, Without<MomentumWindWakeEntity>),
    >,
    mut orb_q: Query<
        (
            Entity,
            &mut MomentumMuzzleOrbEntity,
            &mut Transform,
            &MeshMaterial3d<MomentumOrbMaterial>,
        ),
        (Without<MomentumIconEntity>, Without<MomentumWindWakeEntity>),
    >,
    mut wake_q: Query<
        (Entity, &mut MomentumWindWakeEntity, &mut Transform),
        (Without<MomentumIconEntity>, Without<MomentumMuzzleOrbEntity>),
    >,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt_dur = time.delta();
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.momentum_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    // ۱. به‌روزرسانی عمر امواج شکافتن باد پشت سر هیرو
    for (ent, mut wake, mut tf) in &mut wake_q {
        wake.timer.tick(dt_dur);
        if wake.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        } else {
            let frac = wake.timer.fraction();
            tf.scale = wake.start_scale * Vec3::new(1.0 + frac * 0.35, 1.0, 1.0 + frac * 0.25);
            if let Some(mut mat) = wind_mats.get_mut(&wake.mat_handle) {
                mat.uniforms.params.x = frac;
            }
        }
    }

    // ۲. به‌روزرسانی آیکون سرعت و عدد استک بالای نوار سلامتی هیرو
    let mut existing_icons: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.momentum_buff_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_icons.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.momentum_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۳. به‌روزرسانی گوی انرژی در حال رشد روی نوک لوله تفنگ (متناسب با تعداد استک)
    let mut existing_orbs: Vec<usize> = Vec::new();
    for (ent, mut orb, mut tf, mat_h) in &mut orb_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == orb.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.momentum_buff_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_orbs.push(orb.slot_index);

        if active_stacks > orb.last_stacks {
            orb.flash_remaining = cfg.shake_duration_secs;
        }
        orb.last_stacks = active_stacks;
        orb.flash_remaining = (orb.flash_remaining - dt).max(0.0);
        let flash_frac = (orb.flash_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        let stack_f = (active_stacks as f32 / 5.0).clamp(0.20, 1.0);
        let radius =
            (cfg.orb_base_radius + (active_stacks.saturating_sub(1) as f32) * cfg.orb_radius_per_stack)
                * h.hero_scale
                * (1.0 + flash_frac * 0.28);

        tf.translation = h.muzzle_pos;
        tf.rotation = Quat::from_rotation_y(t * cfg.orb_spin_speed)
            * Quat::from_rotation_x(t * cfg.orb_spin_speed * 0.65);
        tf.scale = Vec3::splat(radius);

        if let Some(mut mat) = orb_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = stack_f;
            mat.uniforms.params.w = flash_frac;
        }
    }

    // ۴. ساخت آیکون + گوی سر لوله + افکت شکافتن باد پشت سر هنگام حرکت
    for h in &sync.heroes {
        if h.is_dead || h.momentum_buff_stacks == 0 {
            wind_state.last_wind_pos.remove(&h.slot_index);
            continue;
        }

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if !existing_icons.contains(&h.slot_index) {
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(MomentumIconMaterial {
                uniforms: MomentumIconUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.momentum_buff_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                MomentumIconEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.momentum_buff_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.momentum_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        if !existing_orbs.contains(&h.slot_index) {
            let sphere_mesh = meshes.add(Sphere::new(1.0).mesh().uv(20, 14));
            let stack_f = (h.momentum_buff_stacks as f32 / 5.0).clamp(0.20, 1.0);
            let radius = (cfg.orb_base_radius
                + (h.momentum_buff_stacks.saturating_sub(1) as f32) * cfg.orb_radius_per_stack)
                * h.hero_scale;
            let mat = orb_mats.add(MomentumOrbMaterial {
                uniforms: MomentumOrbUniforms {
                    core_color: Vec4::new(
                        cfg.core_color_rgb.0,
                        cfg.core_color_rgb.1,
                        cfg.core_color_rgb.2,
                        cfg.orb_bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.edge_color_rgb.0,
                        cfg.edge_color_rgb.1,
                        cfg.edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.orb_spin_speed, stack_f, 1.0),
                },
            });
            commands.spawn((
                MomentumMuzzleOrbEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.momentum_buff_stacks,
                    flash_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(sphere_mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.muzzle_pos).with_scale(Vec3::splat(radius)),
                NotShadowCaster,
            ));
        }

        // افکت شکافته شدن باد پشت سر هیرو هنگام حرکت
        match wind_state.last_wind_pos.get(&h.slot_index).copied() {
            None => {
                wind_state.last_wind_pos.insert(h.slot_index, h.pos);
            }
            Some(prev_pos) => {
                let delta_xz = Vec2::new(h.pos.x - prev_pos.x, h.pos.z - prev_pos.z);
                if delta_xz.length() >= cfg.wind_spawn_distance {
                    let move_dir = Vec3::new(delta_xz.x, 0.0, delta_xz.y).normalize_or_zero();
                    let yaw = (-move_dir.x).atan2(-move_dir.z);
                    let stack_f = (h.momentum_buff_stacks as f32 / 5.0).clamp(0.25, 1.0);
                    let wake_pos = h.pos
                        - move_dir * (cfg.wind_back_offset * h.hero_scale)
                        + Vec3::Y * (cfg.wind_y_offset * h.hero_scale);
                    let start_scale = Vec3::new(
                        cfg.wind_quad_width * h.hero_scale,
                        1.0,
                        cfg.wind_quad_length * h.hero_scale,
                    );
                    let mat_h = wind_mats.add(MomentumWindMaterial {
                        uniforms: MomentumWindUniforms {
                            core_color: Vec4::new(
                                cfg.core_color_rgb.0,
                                cfg.core_color_rgb.1,
                                cfg.core_color_rgb.2,
                                cfg.wind_bloom_intensity,
                            ),
                            edge_color: Vec4::new(
                                cfg.edge_color_rgb.0,
                                cfg.edge_color_rgb.1,
                                cfg.edge_color_rgb.2,
                                1.0,
                            ),
                            params: Vec4::new(0.0, stack_f, 0.0, 0.0),
                        },
                    });
                    commands.spawn((
                        Mesh3d(hanabi.blood_decal_mesh.clone()),
                        MeshMaterial3d(mat_h.clone()),
                        Transform::from_translation(wake_pos)
                            .with_rotation(Quat::from_rotation_y(yaw))
                            .with_scale(start_scale),
                        NotShadowCaster,
                        MomentumWindWakeEntity {
                            timer: Timer::from_seconds(cfg.wind_lifetime_secs, TimerMode::Once),
                            mat_handle: mat_h,
                            start_scale,
                        },
                    ));

                    // ذرات باد Hanabi همراه با موج شکافتن هوا
                    commands.spawn((
                        ParticleEffect::new(hanabi.momentum_wind_streaks.clone()),
                        Transform::from_translation(wake_pos),
                        OneShotVfxDespawn {
                            timer: Timer::from_seconds(
                                cfg.wind_hanabi_lifetime_max_secs + cfg.wind_hanabi_despawn_margin_secs,
                                TimerMode::Once,
                            ),
                        },
                    ));

                    wind_state.last_wind_pos.insert(h.slot_index, h.pos);
                }
            }
        }
    }

    wind_state.last_wind_pos.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.momentum_buff_stacks > 0)
    });
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای هیروی hero_graviton_warden (Magnetic Lock)
// (آیکون آهنربا + عدد استک با لرزش روی هدف + گوی انرژی در حال رشد و قرمزشدن روی نوک تفنگ + آپدیت زمان شیدر تیرهای شارژشده)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct MagneticLockUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MagneticLockMaterial {
    #[uniform(0)]
    pub uniforms: MagneticLockUniforms,
}

impl Material for MagneticLockMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_magnetic_lock.wesl".into()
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
pub struct MagneticOrbUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub red_core_color: Vec4,
    pub red_edge_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct MagneticOrbMaterial {
    #[uniform(0)]
    pub uniforms: MagneticOrbUniforms,
}

impl Material for MagneticOrbMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_magnetic_orb.wesl".into()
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
struct MagneticLockIconEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct MagneticMuzzleOrbEntity {
    slot_index: usize,
    last_stacks: u32,
    flash_remaining: f32,
}

#[allow(clippy::too_many_arguments)]
fn update_magnetic_lock_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<MagneticLockMaterial>>,
    mut orb_mats: ResMut<Assets<MagneticOrbMaterial>>,
    mut graviton_bullet_mats: ResMut<Assets<GravitonBulletMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<
        (
            Entity,
            &mut MagneticLockIconEntity,
            &mut Transform,
            &MeshMaterial3d<MagneticLockMaterial>,
        ),
        Without<MagneticMuzzleOrbEntity>,
    >,
    mut orb_q: Query<
        (
            Entity,
            &mut MagneticMuzzleOrbEntity,
            &mut Transform,
            &MeshMaterial3d<MagneticOrbMaterial>,
        ),
        Without<MagneticLockIconEntity>,
    >,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.magnetic_lock_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());
    let max_steps_f = cfg.bullet_color_steps.max(1) as f32;

    // به‌روزرسانی زمان تمام متریال‌های تیر Graviton (از جمله سطوح شارژشده قرمز)
    for (_, mat) in graviton_bullet_mats.iter_mut() {
        mat.uniforms.params.x = t;
    }

    // ۱. به‌روزرسانی آیکون آهنربا + عدد استک بالای سر هدف
    let mut existing_icons: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.magnetic_lock_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_icons.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.momentum_buff_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.magnetic_lock_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۲. به‌روزرسانی گوی انرژی سر لوله تفنگ hero_graviton_warden (بزرگ‌تر و قرمزتر با افزایش استک)
    let mut existing_orbs: Vec<usize> = Vec::new();
    for (ent, mut orb, mut tf, mat_h) in &mut orb_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == orb.slot_index);
        let owned_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.magnetic_owned_max_stacks)
            .unwrap_or(0);
        if owned_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_orbs.push(orb.slot_index);

        if owned_stacks > orb.last_stacks {
            orb.flash_remaining = cfg.shake_duration_secs;
        }
        orb.last_stacks = owned_stacks;
        orb.flash_remaining = (orb.flash_remaining - dt).max(0.0);
        let flash_frac = (orb.flash_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        let charge_ratio = (owned_stacks as f32 / max_steps_f).clamp(0.0, 1.0);
        let radius = (cfg.orb_base_radius
            + (owned_stacks.saturating_sub(1) as f32) * cfg.orb_radius_per_stack)
            * h.hero_scale
            * (1.0 + flash_frac * 0.28);

        tf.translation = h.muzzle_pos;
        tf.rotation = Quat::from_rotation_y(t * cfg.orb_spin_speed)
            * Quat::from_rotation_x(t * cfg.orb_spin_speed * 0.7);
        tf.scale = Vec3::splat(radius);

        if let Some(mut mat) = orb_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = charge_ratio;
            mat.uniforms.params.w = flash_frac;
        }
    }

    // ۳. ساخت آیکون آهنربا برای اهداف و گوی انرژی سر لوله برای خود hero_graviton_warden
    for h in &sync.heroes {
        if h.is_dead {
            continue;
        }

        if h.magnetic_lock_stacks > 0 && !existing_icons.contains(&h.slot_index) {
            let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 })
                + (if h.momentum_buff_stacks > 0 { 1.0 } else { 0.0 });
            let base_pos = h.pos
                + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(MagneticLockMaterial {
                uniforms: MagneticLockUniforms {
                    core_color: Vec4::new(
                        cfg.icon_core_color_rgb.0,
                        cfg.icon_core_color_rgb.1,
                        cfg.icon_core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.icon_edge_color_rgb.0,
                        cfg.icon_edge_color_rgb.1,
                        cfg.icon_edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.magnetic_lock_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                MagneticLockIconEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.magnetic_lock_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.magnetic_lock_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        if h.magnetic_owned_max_stacks > 0 && !existing_orbs.contains(&h.slot_index) {
            let sphere_mesh = meshes.add(Sphere::new(1.0).mesh().uv(20, 14));
            let charge_ratio = (h.magnetic_owned_max_stacks as f32 / max_steps_f).clamp(0.0, 1.0);
            let radius = (cfg.orb_base_radius
                + (h.magnetic_owned_max_stacks.saturating_sub(1) as f32) * cfg.orb_radius_per_stack)
                * h.hero_scale;
            let mat = orb_mats.add(MagneticOrbMaterial {
                uniforms: MagneticOrbUniforms {
                    core_color: Vec4::new(
                        cfg.orb_base_core_rgb.0,
                        cfg.orb_base_core_rgb.1,
                        cfg.orb_base_core_rgb.2,
                        cfg.orb_bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.orb_base_edge_rgb.0,
                        cfg.orb_base_edge_rgb.1,
                        cfg.orb_base_edge_rgb.2,
                        1.0,
                    ),
                    red_core_color: Vec4::new(
                        cfg.bullet_red_core_rgb.0,
                        cfg.bullet_red_core_rgb.1,
                        cfg.bullet_red_core_rgb.2,
                        1.0,
                    ),
                    red_edge_color: Vec4::new(
                        cfg.bullet_red_edge_rgb.0,
                        cfg.bullet_red_edge_rgb.1,
                        cfg.bullet_red_edge_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.orb_spin_speed, charge_ratio, 1.0),
                },
            });
            commands.spawn((
                MagneticMuzzleOrbEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.magnetic_owned_max_stacks,
                    flash_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(sphere_mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.muzzle_pos).with_scale(Vec3::splat(radius)),
                NotShadowCaster,
            ));
        }
    }
}


// =============================================================================
// سیستم افکت WESL + Hanabi برای هیروی hero_basalt_colossus (Tremor - کاهش دمیج هدف)
// (آیکون شمشیر شکسته + عدد استک با لرزش بالای نوار سلامتی + هاله سیاه جادویی و دود سیاه دور هدف)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
pub struct TremorWeakenUniforms {
    pub core_color: Vec4,
    pub edge_color: Vec4,
    pub params: Vec4,
    pub state_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TremorWeakenMaterial {
    #[uniform(0)]
    pub uniforms: TremorWeakenUniforms,
}

impl Material for TremorWeakenMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_tremor_weaken.wesl".into()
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
pub struct TremorShadowAuraUniforms {
    pub shadow_color: Vec4,
    pub magic_rim_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TremorShadowAuraMaterial {
    #[uniform(0)]
    pub uniforms: TremorShadowAuraUniforms,
}

impl Material for TremorShadowAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_tremor_shadow_aura.wesl".into()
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
struct TremorWeakenIconEntity {
    slot_index: usize,
    last_stacks: u32,
    shake_remaining: f32,
}

#[derive(Component)]
struct TremorShadowAuraEntity {
    slot_index: usize,
}

#[derive(Resource, Default)]
struct TremorSmokeState {
    smoke_timers: std::collections::HashMap<usize, f32>,
}

#[allow(clippy::too_many_arguments)]
fn update_tremor_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    hanabi: Res<HanabiEffectHandles>,
    sync: Res<TacticalAuraSyncState>,
    mut smoke_state: ResMut<TremorSmokeState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut icon_mats: ResMut<Assets<TremorWeakenMaterial>>,
    mut aura_mats: ResMut<Assets<TremorShadowAuraMaterial>>,
    cam_q: Query<&GlobalTransform, (With<Camera3d>, With<HanabiMainCamera>)>,
    mut icon_q: Query<
        (
            Entity,
            &mut TremorWeakenIconEntity,
            &mut Transform,
            &MeshMaterial3d<TremorWeakenMaterial>,
        ),
        Without<TremorShadowAuraEntity>,
    >,
    mut aura_q: Query<
        (
            Entity,
            &TremorShadowAuraEntity,
            &mut Transform,
            &MeshMaterial3d<TremorShadowAuraMaterial>,
        ),
        Without<TremorWeakenIconEntity>,
    >,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let cfg = &config.fx.tremor_vfx;
    let cam_rot = cam_q.iter().next().map(|gt| gt.rotation());

    // ۱. به‌روزرسانی آیکون شمشیر شکسته + عدد استک بالای سر هدف
    let mut existing_icons: Vec<usize> = Vec::new();
    for (ent, mut vfx, mut tf, mat_h) in &mut icon_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.tremor_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_icons.push(vfx.slot_index);

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.momentum_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.magnetic_lock_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if active_stacks > vfx.last_stacks {
            vfx.shake_remaining = cfg.shake_duration_secs;
            commands.spawn((
                ParticleEffect::new(hanabi.tremor_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
        vfx.last_stacks = active_stacks;

        vfx.shake_remaining = (vfx.shake_remaining - dt).max(0.0);
        let shake_frac = (vfx.shake_remaining / cfg.shake_duration_secs).clamp(0.0, 1.0);

        if let Some(cr) = cam_rot {
            tf.rotation = cr;
        }
        let right = tf.right().as_vec3();
        let up = tf.up().as_vec3();
        let shake_x = (t * cfg.shake_frequency).sin() * cfg.shake_amplitude * shake_frac;
        let shake_y =
            (t * cfg.shake_frequency * 1.37).cos() * (cfg.shake_amplitude * 0.65) * shake_frac;
        tf.translation = base_pos + right * shake_x + up * shake_y;
        tf.scale = Vec3::splat(1.0 + cfg.shake_scale_punch * shake_frac);

        if let Some(mut mat) = icon_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.state_params.x = active_stacks as f32;
            mat.uniforms.state_params.y = shake_frac;
        }
    }

    // ۲. به‌روزرسانی هاله سیاه جادویی دور بدن هدف
    let mut existing_auras: Vec<usize> = Vec::new();
    for (ent, aura, mut tf, mat_h) in &mut aura_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == aura.slot_index);
        let active_stacks = hero_opt
            .filter(|h| !h.is_dead)
            .map(|h| h.tremor_stacks)
            .unwrap_or(0);
        if active_stacks == 0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_auras.push(aura.slot_index);
        tf.translation = h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale);
        tf.scale = Vec3::splat(h.hero_scale);
        if let Some(mut mat) = aura_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = (active_stacks as f32 / 5.0).clamp(0.25, 1.0);
        }
    }

    // ۳. ساخت آیکون + هاله سیاه جادویی + دود سیاه جادویی Hanabi دور بدن هدف
    for h in &sync.heroes {
        if h.is_dead || h.tremor_stacks == 0 {
            smoke_state.smoke_timers.remove(&h.slot_index);
            continue;
        }

        let overlap_count = (if h.vision_steal_debuff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.vision_steal_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.blast_mark_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.pistol_slow_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.static_conduit_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.cauterize_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.momentum_buff_stacks > 0 { 1.0 } else { 0.0 })
            + (if h.magnetic_lock_stacks > 0 { 1.0 } else { 0.0 });
        let base_pos = h.pos
            + Vec3::Y * (cfg.base_height * h.hero_scale + overlap_count * cfg.overlap_y_offset);

        if !existing_icons.contains(&h.slot_index) {
            let mut tf = Transform::from_translation(base_pos);
            if let Some(cr) = cam_rot {
                tf.rotation = cr;
            }
            let quad_mesh = meshes.add(Rectangle::new(cfg.quad_width, cfg.quad_height));
            let mat = icon_mats.add(TremorWeakenMaterial {
                uniforms: TremorWeakenUniforms {
                    core_color: Vec4::new(
                        cfg.icon_core_color_rgb.0,
                        cfg.icon_core_color_rgb.1,
                        cfg.icon_core_color_rgb.2,
                        cfg.bloom_intensity,
                    ),
                    edge_color: Vec4::new(
                        cfg.icon_edge_color_rgb.0,
                        cfg.icon_edge_color_rgb.1,
                        cfg.icon_edge_color_rgb.2,
                        1.0,
                    ),
                    params: Vec4::new(t, cfg.pulse_speed, cfg.min_alpha, cfg.max_alpha),
                    state_params: Vec4::new(h.tremor_stacks as f32, 1.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                TremorWeakenIconEntity {
                    slot_index: h.slot_index,
                    last_stacks: h.tremor_stacks,
                    shake_remaining: cfg.shake_duration_secs,
                },
                Mesh3d(quad_mesh),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
            commands.spawn((
                ParticleEffect::new(hanabi.tremor_stack_burst.clone()),
                Transform::from_translation(base_pos),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.stack_burst_lifetime_max_secs + cfg.stack_burst_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }

        if !existing_auras.contains(&h.slot_index) {
            let cyl_mesh = meshes.add(Cylinder::new(cfg.aura_radius, cfg.aura_height));
            let mat = aura_mats.add(TremorShadowAuraMaterial {
                uniforms: TremorShadowAuraUniforms {
                    shadow_color: Vec4::new(
                        cfg.aura_shadow_color_rgb.0,
                        cfg.aura_shadow_color_rgb.1,
                        cfg.aura_shadow_color_rgb.2,
                        cfg.aura_max_opacity,
                    ),
                    magic_rim_color: Vec4::new(
                        cfg.aura_magic_rim_rgb.0,
                        cfg.aura_magic_rim_rgb.1,
                        cfg.aura_magic_rim_rgb.2,
                        cfg.aura_rim_bloom,
                    ),
                    params: Vec4::new(
                        t,
                        cfg.aura_swirl_speed,
                        (h.tremor_stacks as f32 / 5.0).clamp(0.25, 1.0),
                        0.0,
                    ),
                },
            });
            commands.spawn((
                TremorShadowAuraEntity {
                    slot_index: h.slot_index,
                },
                Mesh3d(cyl_mesh),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (cfg.aura_y_offset * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }

        // پخش مداوم دود سیاه جادویی Hanabi دور بدن هدف
        let timer_entry = smoke_state.smoke_timers.entry(h.slot_index).or_insert(0.0);
        *timer_entry += dt;
        if *timer_entry >= cfg.body_smoke_interval_secs {
            *timer_entry = 0.0;
            commands.spawn((
                ParticleEffect::new(hanabi.tremor_shadow_smoke.clone()),
                Transform::from_translation(
                    h.pos + Vec3::Y * (cfg.body_smoke_y_offset * h.hero_scale),
                ),
                OneShotVfxDespawn {
                    timer: Timer::from_seconds(
                        cfg.body_smoke_lifetime_max_secs + cfg.body_smoke_despawn_margin_secs,
                        TimerMode::Once,
                    ),
                },
            ));
        }
    }

    smoke_state.smoke_timers.retain(|slot, _| {
        sync.heroes
            .iter()
            .any(|h| h.slot_index == *slot && !h.is_dead && h.tremor_stacks > 0)
    });
}

// =============================================================================
// سیستم بیوم دو نیمه نقشه (چمنزار متحرک سمت چپ + برگ‌های پاییزی تعاملی سمت راست)
// =============================================================================

#[inline]
fn biome_hash21(x: f32, z: f32) -> f32 {
    let h = (x * 127.1 + z * 311.7).sin() * 43758.5453;
    h - h.floor()
}

fn biome_value_noise_2d(x: f32, z: f32) -> f32 {
    let ix = x.floor();
    let iz = z.floor();
    let fx = x - ix;
    let fz = z - iz;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = biome_hash21(ix, iz);
    let b = biome_hash21(ix + 1.0, iz);
    let c = biome_hash21(ix, iz + 1.0);
    let d = biome_hash21(ix + 1.0, iz + 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

fn biome_fbm_2d(x: f32, z: f32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut px = x;
    let mut pz = z;
    for _ in 0..3 {
        sum += amp * biome_value_noise_2d(px, pz);
        px = px * 2.04 + 13.7;
        pz = pz * 2.04 - 7.9;
        amp *= 0.5;
    }
    sum
}

struct SplitMix64(u64);

impl SplitMix64 {
    #[inline]
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    #[inline]
    fn range_f32(&mut self, min_v: f32, max_v: f32) -> f32 {
        min_v + (max_v - min_v) * self.next_f32()
    }
}

fn dist_sq_point_to_segment_2d(px: f32, pz: f32, ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let abx = bx - ax;
    let abz = bz - az;
    let len_sq = abx * abx + abz * abz;
    if len_sq <= 1e-6 {
        let dx = px - ax;
        let dz = pz - az;
        return dx * dx + dz * dz;
    }
    let t = (((px - ax) * abx + (pz - az) * abz) / len_sq).clamp(0.0, 1.0);
    let cx = ax + abx * t;
    let cz = az + abz * t;
    let dx = px - cx;
    let dz = pz - cz;
    dx * dx + dz * dz
}

fn is_point_clear_for_ground_foliage(
    config: &moba_shared::GameConfig,
    x: f32,
    z: f32,
    want_left: bool,
    min_river_edge_margin: f32,
    lane_clear_margin: f32,
    base_clear_margin: f32,
    tree_clear_radius: f32,
) -> bool {
    let canyon = &config.map.canyon;
    if moba_shared::is_left_of_river(canyon, x, z) != want_left {
        return false;
    }
    if moba_shared::canyon_edge_distance(canyon, x, z) > -min_river_edge_margin {
        return false;
    }

    // خارج از پل مرکزی دایره‌ای
    let br = &config.map.center_bridge;
    let br_s = br.model_transform.scale.0.max(br.model_transform.scale.2);
    let br_r = br.outer_radius * br_s + 1.5;
    let bdx = x - br.model_transform.location.0;
    let bdz = z - br.model_transform.location.2;
    if bdx * bdx + bdz * bdz < br_r * br_r {
        return false;
    }

    // خارج از پایگاه‌های ارتفاعی (Dawn / Dusk High Ground)
    for plat in &config.map.terrains {
        if plat.elevation_tier >= 2 {
            let loc = plat.model_transform.location;
            let hx = plat.size.0 * 0.5 + base_clear_margin;
            let hz = plat.size.2 * 0.5 + base_clear_margin;
            if (x - loc.0).abs() <= hx && (z - loc.2).abs() <= hz {
                return false;
            }
        }
    }

    // خارج از جاده لاین‌ها (Top / Mid / Bot)
    for lane in &config.map.lanes {
        let half_w = lane.width * 0.5 + lane_clear_margin;
        let half_w_sq = half_w * half_w;
        for seg in 0..lane.waypoints.len().saturating_sub(1) {
            let a = lane.waypoints[seg];
            let b = lane.waypoints[seg + 1];
            if dist_sq_point_to_segment_2d(x, z, a.0, a.2, b.0, b.2) < half_w_sq {
                return false;
            }
        }
    }

    // در صورت نیاز، فاصله از تنه درختان
    if tree_clear_radius > 0.0 {
        let tr_sq = tree_clear_radius * tree_clear_radius;
        for tree in &config.map.trees {
            let tl = tree.model_transform.location;
            let dx = x - tl.0;
            let dz = z - tl.2;
            if dx * dx + dz * dz < tr_sq {
                return false;
            }
        }
    }

    true
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct AutumnLeafUniforms {
    pub palette_0: Vec4,
    pub palette_1: Vec4,
    pub palette_2: Vec4,
    pub palette_3: Vec4,
    pub palette_4: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct AutumnLeafMaterial {
    #[uniform(0)]
    pub uniforms: AutumnLeafUniforms,
}

impl Material for AutumnLeafMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/autumn_leaf.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BiomeWalkerSnapshot {
    pub id: u64,
    pub pos: Vec3,
}

#[derive(Resource, Default)]
pub struct BiomeWalkersState {
    pub walkers: Vec<BiomeWalkerSnapshot>,
}

struct AutumnLeafParticle {
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
    ang_vel: Vec3,
    size: f32,
    rest_y: f32,
    phase: f32,
    cell: (i32, i32),
    is_active: bool,
}

#[derive(Resource)]
struct AutumnLeavesFieldState {
    mesh_handle: Handle<Mesh>,
    leaves: Vec<AutumnLeafParticle>,
    grid: HashMap<(i32, i32), Vec<usize>>,
    active_indices: Vec<usize>,
    prev_walker_pos: HashMap<u64, Vec3>,
    canyon: moba_shared::CanyonConfig,
    cfg: moba_shared::AutumnLeavesConfig,
    map_half_extents: (f32, f32),
}

#[inline]
fn leaf_grid_cell(x: f32, z: f32, cell_size: f32) -> (i32, i32) {
    ((x / cell_size).floor() as i32, (z / cell_size).floor() as i32)
}

#[inline]
fn write_leaf_quad_vertices(
    leaf: &AutumnLeafParticle,
    positions: &mut [[f32; 3]],
    normals: &mut [[f32; 3]],
    base_v: usize,
) {
    let rot = Quat::from_euler(EulerRot::YXZ, leaf.yaw, leaf.pitch, leaf.roll);
    let half = leaf.size * 0.5;
    let curl = leaf.size * 0.08;

    // کواد مربعی با انحنای ملایم برای نمایش کامل سیلوت شیدر برگ واقعی (افرا، بلوط و دندانه‌دار)
    let local = [
        Vec3::new(-half, curl, -half), // پایین-چپ (u=0, v=0)
        Vec3::new(half, curl, -half),  // پایین-راست (u=1, v=0)
        Vec3::new(half, curl, half),   // بالا-راست (u=1, v=1)
        Vec3::new(-half, curl, half),  // بالا-چپ (u=0, v=1)
    ];
    let n = (rot * Vec3::Y).normalize_or_zero();
    let n_arr = [n.x, n.y, n.z];
    for i in 0..4 {
        let wp = leaf.pos + rot * local[i];
        positions[base_v + i] = [wp.x, wp.y, wp.z];
        normals[base_v + i] = n_arr;
    }
}

fn init_river_biome_foliage_system(
    mut commands: Commands,
    config: Res<moba_shared::GameConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut leaf_materials: ResMut<Assets<AutumnLeafMaterial>>,
) {
    let biome = &config.map.biome;

    // برگ‌های پاییزی تعاملی سمت راست رودخانه با شیدر واقعی برگ (یک Draw Call دینامیک)
    if biome.autumn_leaves.enabled {
        use bevy::asset::RenderAssetUsages;
        use bevy::mesh::{Indices, PrimitiveTopology};

        let lcfg = &biome.autumn_leaves;
        let half_x = config.map.map_dimensions.0 * 0.5 - 6.0;
        let half_z = config.map.map_dimensions.1 * 0.5 - 6.0;
        let target_leaves = lcfg.leaf_count as usize;
        let mut rng = SplitMix64::new(lcfg.seed);

        let right_trees: Vec<(f32, f32)> = config
            .map
            .trees
            .iter()
            .filter_map(|t| {
                let loc = t.model_transform.location;
                if !moba_shared::is_left_of_river(&config.map.canyon, loc.0, loc.2) {
                    Some((loc.0, loc.2))
                } else {
                    None
                }
            })
            .collect();

        let mut leaves: Vec<AutumnLeafParticle> = Vec::with_capacity(target_leaves);
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let mut positions: Vec<[f32; 3]> = vec![[0.0, 0.0, 0.0]; target_leaves * 4];
        let mut normals: Vec<[f32; 3]> = vec![[0.0, 1.0, 0.0]; target_leaves * 4];
        let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(target_leaves * 4);
        let mut indices: Vec<u32> = Vec::with_capacity(target_leaves * 12);

        let max_attempts = target_leaves * 20;
        let mut attempts = 0usize;

        while leaves.len() < target_leaves && attempts < max_attempts {
            attempts += 1;
            // حدود ۳۵٪ برگ‌ها اطراف درختان پاییزی (tree4) و ۶۵٪ در سراسر زمین سمت راست پخش می‌شوند
            let (lx, lz) = if !right_trees.is_empty() && rng.next_f32() < 0.35 {
                let tidx = (rng.next_u64() as usize) % right_trees.len();
                let (tx, tz) = right_trees[tidx];
                let ang = rng.range_f32(0.0, std::f32::consts::TAU);
                let rad = rng.range_f32(1.8, 11.5);
                (
                    (tx + ang.cos() * rad).clamp(-half_x, half_x),
                    (tz + ang.sin() * rad).clamp(-half_z, half_z),
                )
            } else {
                (rng.range_f32(-half_x, half_x), rng.range_f32(-half_z, half_z))
            };

            if !is_point_clear_for_ground_foliage(
                &config,
                lx,
                lz,
                false,
                lcfg.min_river_edge_margin,
                lcfg.lane_clear_margin,
                lcfg.base_clear_margin,
                0.0,
            ) {
                continue;
            }

            let idx = leaves.len();
            let rest_y = lcfg.ground_y_offset + rng.range_f32(0.0, 0.035);
            let cell = leaf_grid_cell(lx, lz, lcfg.spatial_cell_size);
            let leaf = AutumnLeafParticle {
                pos: Vec3::new(lx, rest_y, lz),
                vel: Vec3::ZERO,
                yaw: rng.range_f32(0.0, std::f32::consts::TAU),
                pitch: rng.range_f32(-0.08, 0.08),
                roll: rng.range_f32(-0.08, 0.08),
                ang_vel: Vec3::ZERO,
                size: rng.range_f32(lcfg.leaf_size_min, lcfg.leaf_size_max),
                rest_y,
                phase: rng.range_f32(0.0, std::f32::consts::TAU),
                cell,
                is_active: false,
            };

            let base_v = idx * 4;
            write_leaf_quad_vertices(&leaf, &mut positions, &mut normals, base_v);

            // کدگذاری نوع برگ (0=افرا، 1=بلوط، 2=دندانه‌دار) و اندیس رنگ پالت (0..4) در بخش صحیح UV
            let species_offset = (idx % 3) as f32;
            let color_offset = (idx % lcfg.palette_rgb.len().min(5)) as f32;
            uvs.push([species_offset + 0.001, color_offset + 0.001]);
            uvs.push([species_offset + 0.999, color_offset + 0.001]);
            uvs.push([species_offset + 0.999, color_offset + 0.999]);
            uvs.push([species_offset + 0.001, color_offset + 0.999]);

            let v0 = base_v as u32;
            indices.extend_from_slice(&[
                v0, v0 + 1, v0 + 2,
                v0, v0 + 2, v0 + 3,
                v0, v0 + 2, v0 + 1,
                v0, v0 + 3, v0 + 2,
            ]);

            grid.entry(cell).or_default().push(idx);
            leaves.push(leaf);
        }

        let actual_verts = leaves.len() * 4;
        positions.truncate(actual_verts);
        normals.truncate(actual_verts);

        let mut leaf_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        leaf_mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        leaf_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        leaf_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        leaf_mesh.insert_indices(Indices::U32(indices));

        let pal_vec4 = |i: usize| -> Vec4 {
            let c = lcfg.palette_rgb[i % lcfg.palette_rgb.len()];
            let lin = Color::srgb(c.0, c.1, c.2).to_linear();
            Vec4::new(lin.red, lin.green, lin.blue, 1.0)
        };

        let mesh_handle = meshes.add(leaf_mesh);
        let leaf_mat = leaf_materials.add(AutumnLeafMaterial {
            uniforms: AutumnLeafUniforms {
                palette_0: pal_vec4(0),
                palette_1: pal_vec4(1),
                palette_2: pal_vec4(2),
                palette_3: pal_vec4(3),
                palette_4: pal_vec4(4),
                params: Vec4::new(lcfg.roughness, lcfg.vein_contrast, lcfg.edge_darkening, 0.0),
            },
        });

        commands.spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(leaf_mat),
            Transform::IDENTITY,
            Visibility::Visible,
            bevy::light::NotShadowCaster,
        ));

        commands.insert_resource(AutumnLeavesFieldState {
            mesh_handle,
            leaves,
            grid,
            active_indices: Vec::new(),
            prev_walker_pos: HashMap::new(),
            canyon: config.map.canyon.clone(),
            cfg: lcfg.clone(),
            map_half_extents: (half_x, half_z),
        });
    }
}

fn update_autumn_leaves_scatter_system(
    time: Res<Time>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    walkers: Res<BiomeWalkersState>,
    field_opt: Option<ResMut<AutumnLeavesFieldState>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }
    let Some(mut field) = field_opt else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0001, 0.05);
    let elapsed = time.elapsed_secs();

    let cell_size = field.cfg.spatial_cell_size;
    let scatter_r = field.cfg.scatter_radius;
    let scatter_r_sq = scatter_r * scatter_r;
    let min_speed = field.cfg.min_walker_speed;
    let cell_span = (scatter_r / cell_size).ceil() as i32;

    // ۱. تشخیص حرکت قهرمان‌ها و کریپ‌ها و اعمال ضربه پخش‌کننده به برگ‌های اطراف
    for w in &walkers.walkers {
        let prev = field.prev_walker_pos.insert(w.id, w.pos);
        let Some(prev_pos) = prev else {
            continue;
        };
        let delta = Vec2::new(w.pos.x - prev_pos.x, w.pos.z - prev_pos.z);
        let dist_moved = delta.length();
        // جلوگیری از انفجار برگ هنگام تلپورت
        if dist_moved > 12.0 {
            continue;
        }
        let speed = dist_moved / dt;
        if speed < min_speed {
            continue;
        }
        // فقط اگر در نیمه راست (پاییزی) یا نزدیک ساحل راست است بررسی کن
        if moba_shared::canyon_river_side_signed(&field.canyon, w.pos.x, w.pos.z) > scatter_r + 2.0 {
            continue;
        }

        let move_dir = delta / dist_moved.max(1e-4);
        let speed_factor = (speed / 8.0).clamp(0.40, 1.85);
        let (cx, cz) = leaf_grid_cell(w.pos.x, w.pos.z, cell_size);

        let mut candidate_leaves: Vec<usize> = Vec::new();
        for gx in (cx - cell_span)..=(cx + cell_span) {
            for gz in (cz - cell_span)..=(cz + cell_span) {
                if let Some(bucket) = field.grid.get(&(gx, gz)) {
                    candidate_leaves.extend_from_slice(bucket);
                }
            }
        }

        let out_imp = field.cfg.scatter_outward_impulse;
        let up_imp = field.cfg.scatter_upward_impulse;
        let swirl_imp = field.cfg.scatter_swirl_impulse;
        let spin_spd = field.cfg.scatter_spin_speed;

        for leaf_idx in candidate_leaves {
            let leaf = &mut field.leaves[leaf_idx];
            let dx = leaf.pos.x - w.pos.x;
            let dz = leaf.pos.z - w.pos.z;
            let d_sq = dx * dx + dz * dz;
            if d_sq > scatter_r_sq {
                continue;
            }
            let d = d_sq.sqrt();
            let falloff = (1.0 - d / scatter_r).clamp(0.0, 1.0);
            let strength = falloff * speed_factor;

            let away = if d > 0.08 {
                Vec2::new(dx / d, dz / d)
            } else {
                Vec2::new(leaf.phase.cos(), leaf.phase.sin())
            };
            let swirl_sign = if leaf_idx % 2 == 0 { 1.0 } else { -1.0 };
            let tangent = Vec2::new(-away.y * swirl_sign, away.x * swirl_sign);

            let jitter = 0.70 + 0.60 * ((leaf.phase * 3.17).sin() * 0.5 + 0.5);
            leaf.vel.x += (away.x * out_imp + tangent.x * swirl_imp + move_dir.x * 1.15) * strength * dt * 14.0;
            leaf.vel.z += (away.y * out_imp + tangent.y * swirl_imp + move_dir.y * 1.15) * strength * dt * 14.0;
            leaf.vel.y = leaf.vel.y.max(up_imp * strength * jitter);

            leaf.ang_vel.x = (leaf.phase.sin() * spin_spd) * strength;
            leaf.ang_vel.y = (swirl_sign * spin_spd * 0.85) * strength;
            leaf.ang_vel.z = (leaf.phase.cos() * spin_spd) * strength;

            if !leaf.is_active {
                leaf.is_active = true;
                field.active_indices.push(leaf_idx);
            }
        }
    }

    if field.active_indices.is_empty() {
        return;
    }

    // ۲. شبیه‌سازی فیزیک سبک فقط برای برگ‌های فعال و به‌روزرسانی مستقیم ورتکس‌های مش
    let gravity = field.cfg.gravity;
    let air_drag_factor = (-field.cfg.air_drag * dt).exp();
    let ground_fric_factor = (-field.cfg.ground_friction * dt).exp();
    let flutter_amp = field.cfg.flutter_amplitude;
    let flutter_freq = field.cfg.flutter_frequency;
    let min_river_margin = field.cfg.min_river_edge_margin;
    let (half_x, half_z) = field.map_half_extents;
    let canyon = field.canyon.clone();

    let mut moved_cells: Vec<(usize, (i32, i32), (i32, i32))> = Vec::new();
    let mut updated_leaves: Vec<usize> = Vec::with_capacity(field.active_indices.len());
    let mut still_active: Vec<usize> = Vec::with_capacity(field.active_indices.len());

    let active_snapshot = std::mem::take(&mut field.active_indices);
    for leaf_idx in active_snapshot {
        let leaf = &mut field.leaves[leaf_idx];
        let airborne = leaf.pos.y > leaf.rest_y + 0.015 || leaf.vel.y > 0.01;

        if airborne {
            leaf.vel.y -= gravity * dt;
            leaf.vel.x *= air_drag_factor;
            leaf.vel.z *= air_drag_factor;
            let flutter = (elapsed * flutter_freq + leaf.phase).sin() * flutter_amp;
            leaf.pos.x += (leaf.vel.x + flutter * 0.35) * dt;
            leaf.pos.z += (leaf.vel.z + (elapsed * flutter_freq * 0.8 + leaf.phase).cos() * flutter_amp * 0.35) * dt;
            leaf.pos.y += leaf.vel.y * dt;

            leaf.yaw += leaf.ang_vel.y * dt;
            leaf.pitch += leaf.ang_vel.x * dt;
            leaf.roll += leaf.ang_vel.z * dt;
            leaf.ang_vel *= air_drag_factor;
        } else {
            leaf.vel.x *= ground_fric_factor;
            leaf.vel.z *= ground_fric_factor;
            leaf.pos.x += leaf.vel.x * dt;
            leaf.pos.z += leaf.vel.z * dt;
            leaf.pitch *= ground_fric_factor;
            leaf.roll *= ground_fric_factor;
        }

        // نگه داشتن برگ در محدوده زمین سمت راست (جلوگیری از سقوط داخل دره)
        leaf.pos.x = leaf.pos.x.clamp(-half_x, half_x);
        leaf.pos.z = leaf.pos.z.clamp(-half_z, half_z);
        if moba_shared::canyon_edge_distance(&canyon, leaf.pos.x, leaf.pos.z) > -min_river_margin {
            leaf.vel.x = -leaf.vel.x * 0.35;
            leaf.vel.z = -leaf.vel.z * 0.35;
        }

        if leaf.pos.y <= leaf.rest_y {
            leaf.pos.y = leaf.rest_y;
            if leaf.vel.y < 0.0 {
                leaf.vel.y = 0.0;
            }
        }

        let new_cell = leaf_grid_cell(leaf.pos.x, leaf.pos.z, cell_size);
        if new_cell != leaf.cell {
            moved_cells.push((leaf_idx, leaf.cell, new_cell));
            leaf.cell = new_cell;
        }

        updated_leaves.push(leaf_idx);

        let horiz_speed_sq = leaf.vel.x * leaf.vel.x + leaf.vel.z * leaf.vel.z;
        let settled = leaf.pos.y <= leaf.rest_y + 0.005
            && leaf.vel.y <= 0.01
            && horiz_speed_sq < 0.008
            && leaf.pitch.abs() < 0.09
            && leaf.roll.abs() < 0.09;

        if settled {
            leaf.pos.y = leaf.rest_y;
            leaf.vel = Vec3::ZERO;
            leaf.ang_vel = Vec3::ZERO;
            leaf.is_active = false;
        } else {
            still_active.push(leaf_idx);
        }
    }
    field.active_indices = still_active;

    for (leaf_idx, old_cell, new_cell) in moved_cells {
        if let Some(bucket) = field.grid.get_mut(&old_cell) {
            if let Some(pos) = bucket.iter().position(|&i| i == leaf_idx) {
                bucket.swap_remove(pos);
            }
        }
        field.grid.entry(new_cell).or_default().push(leaf_idx);
    }

    if let Some(mut mesh) = meshes.get_mut(&field.mesh_handle) {
        let mut pos_copy = if let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            p.clone()
        } else {
            return;
        };
        let mut norm_copy = if let Some(bevy::mesh::VertexAttributeValues::Float32x3(n)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        {
            n.clone()
        } else {
            return;
        };

        for leaf_idx in updated_leaves {
            write_leaf_quad_vertices(&field.leaves[leaf_idx], &mut pos_copy, &mut norm_copy, leaf_idx * 4);
        }

        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos_copy);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, norm_copy);
    }
}


// =============================================================================
// سیستم پویا نشستن برف روی زمین، درختان، کوه‌ها و ساختمان‌ها (ExtendedMaterial)
// =============================================================================

#[derive(Component)]
pub struct SnowSurfaceRoot;

#[derive(Component)]
pub struct SnowConvertedMaterial {
    pub original_handle: Handle<StandardMaterial>,
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct SnowAccumulationUniforms {
    pub snow_color: Vec4,
    pub snow_shadow_tint: Vec4,
    pub night_glow_color: Vec4,
    pub snow_params: Vec4,
    pub detail_params: Vec4,
    pub fx_params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SnowAccumulationExtension {
    #[uniform(100)]
    pub uniforms: SnowAccumulationUniforms,
}

impl MaterialExtension for SnowAccumulationExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/snow_accumulation.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/snow_accumulation.wesl".into()
    }
}

pub type SnowExtendedMaterial = ExtendedMaterial<StandardMaterial, SnowAccumulationExtension>;

#[derive(Resource, Default)]
pub struct SnowAccumulationState {
    pub snow_amount: f32,
    pub night_blend: f32,
    last_pushed_snow: f32,
    last_pushed_night: f32,
    converted_map: HashMap<AssetId<StandardMaterial>, Handle<SnowExtendedMaterial>>,
}

fn build_snow_uniforms(config: &moba_shared::GameConfig, snow_amount: f32, night_blend: f32) -> SnowAccumulationUniforms {
    let s = &config.weather.snow_accumulation;
    let sc = Color::srgb(s.snow_color_rgb.0, s.snow_color_rgb.1, s.snow_color_rgb.2).to_linear();
    let st = Color::srgb(s.snow_shadow_tint_rgb.0, s.snow_shadow_tint_rgb.1, s.snow_shadow_tint_rgb.2).to_linear();
    let ng = Color::srgb(s.night_snow_glow_rgb.0, s.night_snow_glow_rgb.1, s.night_snow_glow_rgb.2).to_linear();
    let water_excl_y = config.map.canyon.water_y + s.water_exclusion_margin;

    SnowAccumulationUniforms {
        snow_color: Vec4::new(sc.red, sc.green, sc.blue, 1.0),
        snow_shadow_tint: Vec4::new(st.red, st.green, st.blue, 1.0),
        night_glow_color: Vec4::new(ng.red, ng.green, ng.blue, 1.0),
        snow_params: Vec4::new(snow_amount, s.slope_threshold, s.slope_softness, s.ground_coverage_boost),
        detail_params: Vec4::new(s.noise_scale, s.noise_strength, s.snow_roughness, night_blend),
        fx_params: Vec4::new(s.sparkle_strength, s.sparkle_scale, water_excl_y, s.night_snow_glow_strength),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_snow_accumulation_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    weather_state: Res<WeatherVfxState>,
    mut snow_state: ResMut<SnowAccumulationState>,
    std_materials: Res<Assets<StandardMaterial>>,
    mut snow_materials: ResMut<Assets<SnowExtendedMaterial>>,
    mut leaf_materials: ResMut<Assets<AutumnLeafMaterial>>,
    roots_q: Query<Entity, With<SnowSurfaceRoot>>,
    children_q: Query<&Children>,
    std_mesh_q: Query<&MeshMaterial3d<StandardMaterial>, Without<SnowConvertedMaterial>>,
    converted_q: Query<(Entity, &SnowConvertedMaterial)>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let s_cfg = &config.weather.snow_accumulation;
    if !s_cfg.enabled {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let want_snow = weather_state.active_weather == Some(WeatherKind::Snowy);
    if want_snow {
        let rate = dt / s_cfg.accumulate_duration_secs.max(0.1);
        snow_state.snow_amount = (snow_state.snow_amount + rate).min(1.0);
    } else {
        let rate = dt / s_cfg.melt_duration_secs.max(0.1);
        snow_state.snow_amount = (snow_state.snow_amount - rate).max(0.0);
    }

    let snow_amt = snow_state.snow_amount;
    let night_b = snow_state.night_blend;

    // به‌روزرسانی میزان نشستن برف روی برگ‌های پاییزی سمت راست
    if (snow_amt - snow_state.last_pushed_snow).abs() > 0.0005 {
        for (_, mat) in leaf_materials.iter_mut() {
            mat.uniforms.params.w = snow_amt;
        }
    }

    // وقتی برف کاملاً آب شد، متریال اصلی StandardMaterial را برمی‌گردانیم
    if snow_amt <= 0.001 {
        if !converted_q.is_empty() {
            for (ent, conv) in &converted_q {
                commands
                    .entity(ent)
                    .remove::<MeshMaterial3d<SnowExtendedMaterial>>()
                    .remove::<SnowConvertedMaterial>()
                    .insert(MeshMaterial3d(conv.original_handle.clone()));
            }
        }
        snow_state.last_pushed_snow = 0.0;
        return;
    }

    let uniforms = build_snow_uniforms(&config, snow_amt, night_b);

    // تبدیل متریال آبجکت‌های محیطی (زمین، درختان، کوه‌ها، برج‌ها و ساختمان‌ها) با حفظ کامل GPU Instancing
    let mut to_convert: Vec<(Entity, Handle<StandardMaterial>)> = Vec::new();
    for root_ent in &roots_q {
        if let Ok(mat_comp) = std_mesh_q.get(root_ent) {
            to_convert.push((root_ent, mat_comp.0.clone()));
        }
        for desc in children_q.iter_descendants(root_ent) {
            if let Ok(mat_comp) = std_mesh_q.get(desc) {
                to_convert.push((desc, mat_comp.0.clone()));
            }
        }
    }

    for (ent, orig_handle) in to_convert {
        let asset_id = orig_handle.id();
        let ext_handle = if let Some(cached) = snow_state.converted_map.get(&asset_id) {
            cached.clone()
        } else if let Some(base_mat) = std_materials.get(&orig_handle) {
            let new_ext = snow_materials.add(ExtendedMaterial {
                base: base_mat.clone(),
                extension: SnowAccumulationExtension { uniforms },
            });
            snow_state.converted_map.insert(asset_id, new_ext.clone());
            new_ext
        } else {
            continue;
        };

        commands
            .entity(ent)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(ext_handle),
                SnowConvertedMaterial {
                    original_handle: orig_handle,
                },
            ));
    }

    // به‌روزرسانی Uniform برف و روشنایی شب روی تمام متریال‌های کش‌شده (بسیار سبک؛ حدود ۲۰ متریال)
    if (snow_amt - snow_state.last_pushed_snow).abs() > 0.0005
        || (night_b - snow_state.last_pushed_night).abs() > 0.0005
    {
        for (_, mat) in snow_materials.iter_mut() {
            mat.extension.uniforms = uniforms;
        }
        snow_state.last_pushed_snow = snow_amt;
        snow_state.last_pushed_night = night_b;
    }
}


/// ساخت مش سه‌بعدی اختصاصی دارت بیو-پزشکی (سوزن تیز در +Y، محفظه آمپول در میانه و ۴ باله صلیبی سبز در عقب)
fn build_bio_dart_mesh(radius: f32, length: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let half_l = (length * 0.5).max(0.15);
    let r_body = radius.max(0.025);
    let segs: usize = 10;

    // پروفایل شعاعی در طول محور Y (از عقب -half_l تا نوک سوزن +half_l)
    // (y_frac in [0..1], radius_scale)
    let profile: [(f32, f32); 7] = [
        (0.00, 0.28), // انتهای دم
        (0.22, 0.42), // پایه آمپول
        (0.30, 1.00), // شروع بدنه آمپول سرم
        (0.68, 1.00), // پایان بدنه آمپول سرم
        (0.76, 0.46), // گلویی سرنگ
        (0.92, 0.16), // بدنه سوزن
        (1.00, 0.02), // نوک تیز سوزن
    ];

    let ring_stride = segs + 1;
    for &(yf, rs) in &profile {
        let y = -half_l + yf * (half_l * 2.0);
        let r = r_body * rs;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let ang = u * std::f32::consts::TAU;
            let (sa, ca) = ang.sin_cos();
            positions.push([ca * r, y, sa * r]);
            normals.push([ca, 0.0, sa]);
            uvs.push([u, yf]);
        }
    }
    for ring in 0..(profile.len() - 1) {
        let base_a = (ring * ring_stride) as u32;
        let base_b = ((ring + 1) * ring_stride) as u32;
        for s in 0..segs {
            let s_u = s as u32;
            indices.extend_from_slice(&[
                base_a + s_u,
                base_b + s_u,
                base_b + s_u + 1,
                base_a + s_u,
                base_b + s_u + 1,
                base_a + s_u + 1,
            ]);
        }
    }

    // ۴ باله صلیبی پایدارکننده در عقب دارت (نمای واضح صلیب/پیکان پزشکی در دوربین ایزومتریک)
    let fin_y0 = -half_l;
    let fin_y1 = -half_l + (half_l * 2.0) * 0.28;
    let fin_outer = r_body * 2.55;
    let fin_inner = r_body * 0.30;
    for k in 0..4 {
        let ang = (k as f32) * std::f32::consts::FRAC_PI_2;
        let (sa, ca) = ang.sin_cos();
        let nx = -sa;
        let nz = ca;
        let p0 = [ca * fin_inner, fin_y0, sa * fin_inner];
        let p1 = [ca * fin_outer, fin_y0, sa * fin_outer];
        let p2 = [ca * fin_outer * 0.72, fin_y1, sa * fin_outer * 0.72];
        let p3 = [ca * fin_inner, fin_y1, sa * fin_inner];
        // دو طرف باله تا از هر زاویه دوربین دیده شود
        for &sign in &[1.0_f32, -1.0_f32] {
            let base = positions.len() as u32;
            let n = [nx * sign, 0.0, nz * sign];
            positions.extend_from_slice(&[p0, p1, p2, p3]);
            normals.extend_from_slice(&[n, n, n, n]);
            uvs.extend_from_slice(&[[0.0, 0.02], [1.0, 0.02], [1.0, 0.24], [0.0, 0.24]]);
            if sign > 0.0 {
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            } else {
                indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn build_jagged_boulder_mesh(radius: f32) -> Mesh {
    let mut mesh = Sphere::new(radius).mesh().uv(8, 6);
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in positions.iter_mut() {
            let v = Vec3::from_array(*p);
            let len = v.length().max(1e-4);
            let d = v / len;
            let n1 = (d.x * 7.3 + d.y * 5.1).sin() * (d.z * 6.7 - d.y * 4.3).cos();
            let n2 = (d.x * 13.1 - d.z * 11.7).cos() * (d.y * 9.3).sin();
            let jitter = (1.0 + n1 * 0.22 + n2 * 0.12).clamp(0.72, 1.28);
            let scaled = v * jitter;
            *p = [scaled.x, scaled.y * 0.88, scaled.z];
        }
    }
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh
}

fn update_rock_debris_chunks_system(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Transform, &mut RockDebrisChunk)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for (ent, mut tf, mut chunk) in &mut q {
        chunk.timer.tick(time.delta());
        if chunk.timer.is_finished() {
            commands.entity(ent).despawn();
            continue;
        }
        chunk.velocity.y -= 22.0 * dt;
        tf.translation += chunk.velocity * dt;
        if tf.translation.y < chunk.floor_y {
            tf.translation.y = chunk.floor_y;
            chunk.velocity.y = chunk.velocity.y.abs() * 0.34;
            chunk.velocity.x *= 0.68;
            chunk.velocity.z *= 0.68;
        }
        tf.rotation *= Quat::from_euler(
            EulerRot::XYZ,
            chunk.angular_vel.x * dt,
            chunk.angular_vel.y * dt,
            chunk.angular_vel.z * dt,
        );
        let frac = 1.0 - chunk.timer.fraction();
        let shrink = (frac / 0.30).clamp(0.0, 1.0);
        tf.scale = Vec3::splat(chunk.base_scale * shrink);
    }
}

#[derive(Resource, Default)]
struct BulletShaderPrewarmState {
    did_spawn: bool,
}

#[derive(Component, Clone)]
struct BulletShaderPrewarmDummy {
    frames_left: u8,
}

#[derive(SystemParam)]
struct PrewarmExtraVfxMaterials<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    trail_mats: ResMut<'w, Assets<BulletTrailMaterial>>,
    flash_mats: ResMut<'w, Assets<MuzzleFlashMaterial>>,
    ring_mats: ResMut<'w, Assets<ShockwaveRingMaterial>>,
    blood_mats: ResMut<'w, Assets<BloodSplatterMaterial>>,
    soul_orb_mats: ResMut<'w, Assets<SoulOrbMaterial>>,
    soul_burst_mats: ResMut<'w, Assets<SoulOrbBurstMaterial>>,
    snow_track_mats: ResMut<'w, Assets<SnowGroundTrackMaterial>>,
    snow_spray_mats: ResMut<'w, Assets<SnowSprayMaterial>>,
    terrain_track_mats: ResMut<'w, Assets<TerrainActionTrackMaterial>>,
    terrain_spray_mats: ResMut<'w, Assets<TerrainActionSprayMaterial>>,
    grenade_body_mats: ResMut<'w, Assets<GrenadeBodyMaterial>>,
    grenade_aura_mats: ResMut<'w, Assets<GrenadeAuraMaterial>>,
    grenade_intercept_mats: ResMut<'w, Assets<GrenadeInterceptMaterial>>,
    grenade_intercept_add_mats: ResMut<'w, Assets<GrenadeInterceptAddMaterial>>,
}

fn prewarm_bullet_vfx_shaders_system(
    mut commands: Commands,
    mut prewarm_state: ResMut<BulletShaderPrewarmState>,
    registry: Res<BulletVfxRegistry>,
    cam_q: Query<(&Camera, &GlobalTransform), (With<Camera3d>, With<HanabiMainCamera>)>,
    mut dummy_q: Query<(Entity, &mut BulletShaderPrewarmDummy)>,
    mut extra: PrewarmExtraVfxMaterials,
) {
    for (ent, mut d) in &mut dummy_q {
        if d.frames_left == 0 {
            commands.entity(ent).despawn();
        } else {
            d.frames_left -= 1;
        }
    }
    if prewarm_state.did_spawn || registry.entries.is_empty() {
        return;
    }
    // فیلتر دقیق با HanabiMainCamera و اطمینان از فعال بودن دوربین تا Prewarm حتماً روی GPU رندر و کامپایل شود
    let Some((_, cam_gtf)) = cam_q.iter().find(|(cam, _)| cam.is_active) else {
        return;
    };
    prewarm_state.did_spawn = true;
    let pos = cam_gtf.translation() + cam_gtf.forward().as_vec3() * 4.0;
    let tf = Transform::from_translation(pos).with_scale(Vec3::splat(0.0001));
    const PREWARM_HOLD_FRAMES: u8 = 8;
    registry.spawn_all_prewarm_dummies(
        &mut commands,
        tf,
        BulletShaderPrewarmDummy {
            frames_left: PREWARM_HOLD_FRAMES,
        },
    );

    // پیش‌کامپایل شیدرهای WESL پرکاربرد (Soul Orb، تیراندازی، برف و زمین) در ابتدای بازی برای حذف لگ اولین فریم
    let tiny_mesh = extra.meshes.add(Plane3d::default().mesh().size(0.1, 0.1));
    let dummy_comp = BulletShaderPrewarmDummy {
        frames_left: PREWARM_HOLD_FRAMES,
    };

    let trail_m = extra.trail_mats.add(BulletTrailMaterial {
        uniforms: BulletTrailUniforms {
            core_color: Vec4::ONE,
            wave_color: Vec4::ONE,
            params: Vec4::ZERO,
            style_params: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(trail_m), tf, NotShadowCaster, dummy_comp.clone()));

    let flash_m = extra.flash_mats.add(MuzzleFlashMaterial {
        uniforms: MuzzleFlashUniforms {
            core_color: Vec4::ONE,
            edge_color: Vec4::ONE,
            params: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(flash_m), tf, NotShadowCaster, dummy_comp.clone()));

    let ring_m = extra.ring_mats.add(ShockwaveRingMaterial {
        uniforms: ShockwaveUniforms {
            core_color: Vec4::ONE,
            edge_color: Vec4::ONE,
            params: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(ring_m), tf, NotShadowCaster, dummy_comp.clone()));

    let blood_m = extra.blood_mats.add(BloodSplatterMaterial {
        uniforms: BloodSplatterUniforms {
            core_color: Vec4::ONE,
            edge_color: Vec4::ONE,
            params: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(blood_m), tf, NotShadowCaster, dummy_comp.clone()));

    let orb_m = extra.soul_orb_mats.add(SoulOrbMaterial {
        uniforms: SoulOrbUniforms {
            core_color: Vec4::ONE,
            rim_color: Vec4::ONE,
            params: Vec4::new(0.0, 1.0, 0.0, 1.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(orb_m), tf, NotShadowCaster, dummy_comp.clone()));

    let burst_m = extra.soul_burst_mats.add(SoulOrbBurstMaterial {
        uniforms: SoulOrbBurstUniforms {
            color_primary: Vec4::ONE,
            color_core: Vec4::ONE,
            params: Vec4::new(0.0, 0.0, 1.0, 0.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(burst_m), tf, NotShadowCaster, dummy_comp.clone()));

    let st_m = extra.snow_track_mats.add(SnowGroundTrackMaterial {
        uniforms: SnowGroundTrackUniforms {
            rim_color: Vec4::ONE,
            shadow_color: Vec4::ONE,
            params: Vec4::ZERO,
            meta: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(st_m), tf, NotShadowCaster, dummy_comp.clone()));

    let ss_m = extra.snow_spray_mats.add(SnowSprayMaterial {
        uniforms: SnowSprayUniforms {
            core_color: Vec4::ONE,
            shadow_color: Vec4::ONE,
            params: Vec4::ZERO,
            meta: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(ss_m), tf, NotShadowCaster, dummy_comp.clone()));

    let tt_m = extra.terrain_track_mats.add(TerrainActionTrackMaterial {
        uniforms: TerrainActionTrackUniforms {
            primary_color: Vec4::ONE,
            secondary_color: Vec4::ONE,
            params: Vec4::ZERO,
            fx_data: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(tt_m), tf, NotShadowCaster, dummy_comp.clone()));

    let ts_m = extra.terrain_spray_mats.add(TerrainActionSprayMaterial {
        uniforms: TerrainActionSprayUniforms {
            core_color: Vec4::ONE,
            shadow_color: Vec4::ONE,
            params: Vec4::ZERO,
            fx_data: Vec4::ZERO,
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(ts_m), tf, NotShadowCaster, dummy_comp.clone()));

    // پیش‌کامپایل شیدرهای WESL نارنجک (بدنه، هاله، رد حرکت و انفجار هوایی) برای حذف کامل لگ اولین پرتاب
    let gb_m = extra.grenade_body_mats.add(GrenadeBodyMaterial {
        uniforms: GrenadeBodyUniforms {
            effect_color: Vec4::ONE,
            params: Vec4::new(0.0, 22.0, 0.0, 0.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(gb_m), tf, NotShadowCaster, dummy_comp.clone()));

    let ga_m = extra.grenade_aura_mats.add(GrenadeAuraMaterial {
        uniforms: GrenadeBodyUniforms {
            effect_color: Vec4::ONE,
            params: Vec4::new(0.0, 22.0, 0.0, 1.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(ga_m), tf, NotShadowCaster, dummy_comp.clone()));

    let gi_m = extra.grenade_intercept_mats.add(GrenadeInterceptMaterial {
        uniforms: GrenadeInterceptUniforms {
            effect_color: Vec4::ONE,
            params: Vec4::new(0.0, 1.0, 0.0, 0.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh.clone()), MeshMaterial3d(gi_m), tf, NotShadowCaster, dummy_comp.clone()));

    let gia_m = extra.grenade_intercept_add_mats.add(GrenadeInterceptAddMaterial {
        uniforms: GrenadeInterceptUniforms {
            effect_color: Vec4::ONE,
            params: Vec4::new(0.0, 4.0, 0.0, 0.0),
        },
    });
    commands.spawn((Mesh3d(tiny_mesh), MeshMaterial3d(gia_m), tf, NotShadowCaster, dummy_comp));
}
// =============================================================================
// AAA WESL Grenade Body + Additive HDR Aura + Flight Trails + Mid-Air Intercept VFX
// =============================================================================

pub fn grenade_effect_color_rgb(config: &GameConfig, kind: GrenadeKind) -> (f32, f32, f32) {
    let ge = &config.fx.grenade_explosion_vfx;
    match kind {
        GrenadeKind::Explosive => ge.fireball_edge_rgb,
        GrenadeKind::Smoke => ge.smoke_color_rgb,
        GrenadeKind::Sonic => ge.sonic_color_rgb,
        GrenadeKind::Fire => ge.fire_core_rgb,
        GrenadeKind::Slow => ge.slow_color_rgb,
        GrenadeKind::StaminaDrain => ge.stamina_drain_color_rgb,
        GrenadeKind::Disarm => ge.disarm_color_rgb,
        GrenadeKind::Vision => ge.vision_color_rgb,
        GrenadeKind::GravityVortex => ge.vortex_core_rgb,
        GrenadeKind::TectonicWall => ge.wall_crack_rgb,
        GrenadeKind::BioNano => ge.bionano_heal_rgb,
        GrenadeKind::StasisDome => (0.20, 0.88, 1.0),
        GrenadeKind::LaserTripwire => (1.0, 0.34, 0.18),
        GrenadeKind::HoloDecoy => (0.76, 0.28, 1.0),
        GrenadeKind::EclipseOrb => (0.48, 0.22, 0.95),
        GrenadeKind::SeedlingPod => (0.24, 0.90, 0.44),
        GrenadeKind::GaussOvercharge => (0.28, 0.84, 1.0),
    }
}

#[derive(ShaderType, Debug, Clone)]
pub struct GrenadeBodyUniforms {
    pub effect_color: Vec4,
    pub params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct GrenadeBodyMaterial {
    #[uniform(0)]
    pub uniforms: GrenadeBodyUniforms,
}

impl Material for GrenadeBodyMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_grenade_body.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Opaque
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct GrenadeAuraMaterial {
    #[uniform(0)]
    pub uniforms: GrenadeBodyUniforms,
}

impl Material for GrenadeAuraMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_grenade_body.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(ShaderType, Debug, Clone)]
struct GrenadeInterceptUniforms {
    effect_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct GrenadeInterceptMaterial {
    #[uniform(0)]
    uniforms: GrenadeInterceptUniforms,
}

impl Material for GrenadeInterceptMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_grenade_intercept.wesl".into()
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

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct GrenadeInterceptAddMaterial {
    #[uniform(0)]
    uniforms: GrenadeInterceptUniforms,
}

impl Material for GrenadeInterceptAddMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_grenade_intercept.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Resource, Default)]
pub struct GrenadeInterceptVfxQueue(pub Vec<(Vec3, GrenadeKind)>);

#[derive(Resource, Default)]
pub struct GrenadeFlightTrailQueue(pub Vec<(Vec3, GrenadeKind, bool)>);

#[derive(Component)]
struct GrenadeInterceptParticle {
    timer: Timer,
    vel: Vec3,
    gravity: f32,
    drag: f32,
    start_scale: Vec3,
    end_scale: Vec3,
    stretch_along_vel: bool,
    blend_mat: Option<Handle<GrenadeInterceptMaterial>>,
    add_mat: Option<Handle<GrenadeInterceptAddMaterial>>,
}

fn update_grenade_intercept_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut body_mats: ResMut<Assets<GrenadeBodyMaterial>>,
    mut aura_mats: ResMut<Assets<GrenadeAuraMaterial>>,
    mut blend_mats: ResMut<Assets<GrenadeInterceptMaterial>>,
    mut add_mats: ResMut<Assets<GrenadeInterceptAddMaterial>>,
    mut queue: ResMut<GrenadeInterceptVfxQueue>,
    mut trail_queue: ResMut<GrenadeFlightTrailQueue>,
    mut particle_q: Query<(Entity, &mut Transform, &mut GrenadeInterceptParticle)>,
    mut shared_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
    mut rng_seed: Local<u32>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    if *rng_seed == 0 {
        *rng_seed = 0x51A7_BEEF;
    }

    // 1. Update elapsed time on all active blinking grenade WESL core & additive aura materials
    for (_, mat) in body_mats.iter_mut() {
        mat.uniforms.params.x = t;
    }
    for (_, mat) in aura_mats.iter_mut() {
        mat.uniforms.params.x = t;
    }

    let (sphere_mesh, ring_mesh) = shared_meshes
        .get_or_insert_with(|| {
            (
                meshes.add(Sphere::new(0.5)),
                meshes.add(Torus::new(0.055, 0.5)),
            )
        })
        .clone();

    // 2. Spawn luminous in-flight grenade arc trail sparks, wisps & periodic strobe pulse rings
    if !trail_queue.0.is_empty() {
        let trails: Vec<(Vec3, GrenadeKind, bool)> = trail_queue.0.drain(..).collect();
        for (pos, kind, emit_pulse) in trails {
            let rgb = grenade_effect_color_rgb(&config, kind);
            let effect_vec = Vec4::new(rgb.0, rgb.1, rgb.2, 1.0);
            let r1 = next_vfx_rand(&mut rng_seed);
            let r2 = next_vfx_rand(&mut rng_seed);
            let r3 = next_vfx_rand(&mut rng_seed);
            let jitter = Vec3::new((r1 - 0.5) * 0.22, (r2 - 0.5) * 0.22, (r3 - 0.5) * 0.22);

            // Bright HDR trail spark
            let spark_mat = add_mats.add(GrenadeInterceptAddMaterial {
                uniforms: GrenadeInterceptUniforms {
                    effect_color: effect_vec,
                    params: Vec4::new(0.0, 4.0, r1 * 100.0, 0.0),
                },
            });
            commands.spawn((
                Mesh3d(sphere_mesh.clone()),
                MeshMaterial3d(spark_mat.clone()),
                Transform::from_translation(pos + jitter).with_scale(Vec3::splat(0.26)),
                NotShadowCaster,
                GrenadeInterceptParticle {
                    timer: Timer::from_seconds(0.32, TimerMode::Once),
                    vel: jitter * 2.2 + Vec3::Y * 0.4,
                    gravity: 1.5,
                    drag: 3.0,
                    start_scale: Vec3::splat(0.28),
                    end_scale: Vec3::splat(0.02),
                    stretch_along_vel: false,
                    blend_mat: None,
                    add_mat: Some(spark_mat),
                },
            ));

            // Soft white smoke wisp along arc
            let wisp_mat = blend_mats.add(GrenadeInterceptMaterial {
                uniforms: GrenadeInterceptUniforms {
                    effect_color: effect_vec,
                    params: Vec4::new(0.0, 1.0, r2 * 100.0, 0.0),
                },
            });
            commands.spawn((
                Mesh3d(sphere_mesh.clone()),
                MeshMaterial3d(wisp_mat.clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(0.22)),
                NotShadowCaster,
                GrenadeInterceptParticle {
                    timer: Timer::from_seconds(0.38, TimerMode::Once),
                    vel: Vec3::Y * 0.65,
                    gravity: 0.0,
                    drag: 2.0,
                    start_scale: Vec3::splat(0.22),
                    end_scale: Vec3::splat(0.75),
                    stretch_along_vel: false,
                    blend_mat: Some(wisp_mat),
                    add_mat: None,
                },
            ));

            // Periodic expanding strobe pulse ring so the grenade grabs attention in 5v5 fights
            if emit_pulse {
                let p_mat = add_mats.add(GrenadeInterceptAddMaterial {
                    uniforms: GrenadeInterceptUniforms {
                        effect_color: effect_vec,
                        params: Vec4::new(0.0, 3.0, 0.0, 0.0),
                    },
                });
                commands.spawn((
                    Mesh3d(ring_mesh.clone()),
                    MeshMaterial3d(p_mat.clone()),
                    Transform::from_translation(pos).with_scale(Vec3::splat(0.45)),
                    NotShadowCaster,
                    GrenadeInterceptParticle {
                        timer: Timer::from_seconds(0.24, TimerMode::Once),
                        vel: Vec3::ZERO,
                        gravity: 0.0,
                        drag: 0.0,
                        start_scale: Vec3::splat(0.45),
                        end_scale: Vec3::splat(2.1),
                        stretch_along_vel: false,
                        blend_mat: None,
                        add_mat: Some(p_mat),
                    },
                ));
            }
        }
    }

    // 3. Spawn AAA multi-layer mid-air interception bursts
    if !queue.0.is_empty() {
        let events: Vec<(Vec3, GrenadeKind)> = queue.0.drain(..).collect();
        for (pos, kind) in events {
            let rgb = grenade_effect_color_rgb(&config, kind);
            let effect_vec = Vec4::new(rgb.0, rgb.1, rgb.2, 1.0);

            // Layer 1: Blinding HDR starburst core flash (mode = 2.0, Add)
            let flash_mat = add_mats.add(GrenadeInterceptAddMaterial {
                uniforms: GrenadeInterceptUniforms {
                    effect_color: effect_vec,
                    params: Vec4::new(0.0, 2.0, 0.0, 0.0),
                },
            });
            commands.spawn((
                Mesh3d(sphere_mesh.clone()),
                MeshMaterial3d(flash_mat.clone()),
                Transform::from_translation(pos).with_scale(Vec3::splat(0.45)),
                NotShadowCaster,
                GrenadeInterceptParticle {
                    timer: Timer::from_seconds(0.26, TimerMode::Once),
                    vel: Vec3::ZERO,
                    gravity: 0.0,
                    drag: 0.0,
                    start_scale: Vec3::splat(0.45),
                    end_scale: Vec3::splat(3.8),
                    stretch_along_vel: false,
                    blend_mat: None,
                    add_mat: Some(flash_mat),
                },
            ));

            // Layer 2: Double 3D supersonic shockwave rings (horizontal + tilted, mode = 3.0, Add)
            for rot in [
                Quat::IDENTITY,
                Quat::from_euler(EulerRot::XYZ, 0.85, 0.4, 0.65),
            ] {
                let r_mat = add_mats.add(GrenadeInterceptAddMaterial {
                    uniforms: GrenadeInterceptUniforms {
                        effect_color: effect_vec,
                        params: Vec4::new(0.0, 3.0, 0.0, 0.0),
                    },
                });
                commands.spawn((
                    Mesh3d(ring_mesh.clone()),
                    MeshMaterial3d(r_mat.clone()),
                    Transform::from_translation(pos)
                        .with_rotation(rot)
                        .with_scale(Vec3::splat(0.55)),
                    NotShadowCaster,
                    GrenadeInterceptParticle {
                        timer: Timer::from_seconds(0.36, TimerMode::Once),
                        vel: Vec3::ZERO,
                        gravity: 0.0,
                        drag: 0.0,
                        start_scale: Vec3::splat(0.55),
                        end_scale: Vec3::splat(5.2),
                        stretch_along_vel: false,
                        blend_mat: None,
                        add_mat: Some(r_mat),
                    },
                ));
            }

            // Intense dynamic PointLight illuminating the battlefield below the air-burst
            commands.spawn((
                PointLight {
                    color: Color::srgb(rgb.0, rgb.1, rgb.2),
                    intensity: 650_000.0,
                    range: 15.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(pos),
                OneShotLightFade {
                    timer: Timer::from_seconds(0.32, TimerMode::Once),
                    initial_intensity: 650_000.0,
                },
            ));

            // Layer 3: 36 chunky glossy HDR liquid-energy droplets spraying in a 360-degree 3D splash
            for _ in 0..36 {
                let r1 = next_vfx_rand(&mut rng_seed);
                let r2 = next_vfx_rand(&mut rng_seed);
                let r3 = next_vfx_rand(&mut rng_seed);
                let theta = r1 * std::f32::consts::TAU;
                let cos_phi = r2 * 2.0 - 1.0;
                let sin_phi = (1.0 - cos_phi * cos_phi).max(0.0).sqrt();
                let dir = Vec3::new(sin_phi * theta.cos(), cos_phi, sin_phi * theta.sin())
                    .normalize_or_zero();
                let speed = 5.5 + r3 * 8.2;
                let vel = dir * speed + Vec3::Y * (2.0 + r2 * 4.5);
                let life = 0.55 + r3 * 0.42;
                let drop_s = 0.24 + r1 * 0.20;
                let drop_mat = add_mats.add(GrenadeInterceptAddMaterial {
                    uniforms: GrenadeInterceptUniforms {
                        effect_color: effect_vec,
                        params: Vec4::new(0.0, 0.0, r1 * 100.0, 0.0),
                    },
                });
                commands.spawn((
                    Mesh3d(sphere_mesh.clone()),
                    MeshMaterial3d(drop_mat.clone()),
                    Transform::from_translation(pos + dir * 0.20)
                        .with_scale(Vec3::new(drop_s, drop_s, drop_s * 2.8)),
                    NotShadowCaster,
                    GrenadeInterceptParticle {
                        timer: Timer::from_seconds(life, TimerMode::Once),
                        vel,
                        gravity: 15.5,
                        drag: 1.0,
                        start_scale: Vec3::new(drop_s, drop_s, drop_s * 3.0),
                        end_scale: Vec3::new(drop_s * 0.30, drop_s * 0.30, drop_s * 1.1),
                        stretch_along_vel: true,
                        blend_mat: None,
                        add_mat: Some(drop_mat),
                    },
                ));
            }

            // Layer 4: 18 voluminous billowy white mid-air smoke clouds expanding & hanging in the air
            for _ in 0..18 {
                let r1 = next_vfx_rand(&mut rng_seed);
                let r2 = next_vfx_rand(&mut rng_seed);
                let r3 = next_vfx_rand(&mut rng_seed);
                let theta = r1 * std::f32::consts::TAU;
                let cos_phi = r2 * 1.5 - 0.55;
                let sin_phi = (1.0 - (cos_phi.clamp(-1.0, 1.0)).powi(2)).max(0.0).sqrt();
                let dir = Vec3::new(sin_phi * theta.cos(), cos_phi, sin_phi * theta.sin())
                    .normalize_or_zero();
                let speed = 1.6 + r3 * 2.8;
                let vel = dir * speed + Vec3::Y * (1.0 + r2 * 1.5);
                let life = 0.85 + r3 * 0.50;
                let start_s = 0.55 + r1 * 0.35;
                let end_s = 1.85 + r2 * 1.05;
                let smoke_mat = blend_mats.add(GrenadeInterceptMaterial {
                    uniforms: GrenadeInterceptUniforms {
                        effect_color: effect_vec,
                        params: Vec4::new(0.0, 1.0, r3 * 100.0, 0.0),
                    },
                });
                commands.spawn((
                    Mesh3d(sphere_mesh.clone()),
                    MeshMaterial3d(smoke_mat.clone()),
                    Transform::from_translation(pos + dir * 0.32).with_scale(Vec3::splat(start_s)),
                    NotShadowCaster,
                    GrenadeInterceptParticle {
                        timer: Timer::from_seconds(life, TimerMode::Once),
                        vel,
                        gravity: 0.0,
                        drag: 2.4,
                        start_scale: Vec3::splat(start_s),
                        end_scale: Vec3::splat(end_s),
                        stretch_along_vel: false,
                        blend_mat: Some(smoke_mat),
                        add_mat: None,
                    },
                ));
            }
        }
    }

    // 4. Step all active intercept & flight-trail particles
    for (ent, mut tf, mut p) in &mut particle_q {
        p.timer.tick(time.delta());
        if p.timer.is_finished() {
            commands.entity(ent).despawn();
            continue;
        }
        let age = p.timer.fraction();
        p.vel.y -= p.gravity * dt;
        if p.drag > 0.0 {
            let damp = (1.0 - p.drag * dt).max(0.05);
            p.vel *= damp;
        }
        tf.translation += p.vel * dt;
        tf.scale = p.start_scale.lerp(p.end_scale, age);
        if p.stretch_along_vel && p.vel.length_squared() > 0.04 {
            let look_dir = p.vel.normalize();
            tf.look_to(look_dir, Vec3::Y);
        }
        if let Some(ref h) = p.blend_mat {
            if let Some(mut mat) = blend_mats.get_mut(h) {
                mat.uniforms.params.x = age;
            }
        }
        if let Some(ref h) = p.add_mat {
            if let Some(mut mat) = add_mats.get_mut(h) {
                mat.uniforms.params.x = age;
            }
        }
    }
}

// =============================================================================
// سیستم رندر و انفجار WESL گوی طلایی سربازان لاین (vfx_soul_orb.wesl و vfx_soul_orb_burst.wesl)
// =============================================================================

#[derive(ShaderType, Debug, Clone)]
struct SoulOrbUniforms {
    core_color: Vec4,
    rim_color: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct SoulOrbMaterial {
    #[uniform(0)]
    uniforms: SoulOrbUniforms,
}

impl Material for SoulOrbMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_soul_orb.wesl".into()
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
struct SoulOrbBurstUniforms {
    color_primary: Vec4,
    color_core: Vec4,
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
struct SoulOrbBurstMaterial {
    #[uniform(0)]
    uniforms: SoulOrbBurstUniforms,
}

impl Material for SoulOrbBurstMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_soul_orb_burst.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Resource, Default)]
pub struct LatestSoulOrbs(pub Vec<moba_shared::SoulOrbSnapshot>);

#[derive(Resource, Default)]
pub struct SoulOrbBurstVfxQueue(pub Vec<(Vec3, bool)>);

#[derive(Component)]
struct SoulOrbVisual {
    orb_id: u64,
    is_halo: bool,
    mat_handle: Handle<SoulOrbMaterial>,
}

#[derive(Component)]
struct SoulOrbBurstParticle {
    timer: Timer,
    vel: Vec3,
    gravity: f32,
    drag: f32,
    start_scale: Vec3,
    end_scale: Vec3,
    mode: f32,
    glow: f32,
    seed: f32,
    stretch_along_vel: bool,
    mat_handle: Handle<SoulOrbBurstMaterial>,
    owns_mat: bool,
}

fn cleanup_soul_orb_vfx_on_exit_system(
    mut commands: Commands,
    mut orbs: ResMut<LatestSoulOrbs>,
    mut bursts: ResMut<SoulOrbBurstVfxQueue>,
    orb_q: Query<Entity, With<SoulOrbVisual>>,
    burst_q: Query<Entity, With<SoulOrbBurstParticle>>,
) {
    orbs.0.clear();
    bursts.0.clear();
    for ent in &orb_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &burst_q {
        safe_despawn(&mut commands, ent);
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_soul_orbs_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    orbs_res: Res<LatestSoulOrbs>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut orb_mats: ResMut<Assets<SoulOrbMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut existing_q: Query<(Entity, &SoulOrbVisual, &mut Transform)>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
    mut present_ids: Local<std::collections::HashSet<u64>>,
) {
    let so = &config.creeps.soul_orb;
    let t = time.elapsed_secs();

    let (sphere_mesh, halo_mesh) = cached_meshes
        .get_or_insert_with(|| {
            (
                meshes.add(Sphere::new(1.0).mesh().uv(16, 12)),
                meshes.add(Plane3d::default().mesh().size(2.0, 2.0)),
            )
        })
        .clone();

    present_ids.clear();
    for (ent, vis, mut tf) in &mut existing_q {
        if let Some(orb) = orbs_res.0.iter().find(|o| o.id == vis.orb_id) {
            present_ids.insert(vis.orb_id);
            let rem_ratio = (orb.remaining_secs / orb.total_secs.max(0.01)).clamp(0.0, 1.0);
            tf.translation = orb.pos;
            if vis.is_halo {
                tf.rotation = Quat::from_rotation_y(t * 2.8)
                    * Quat::from_rotation_x(0.45 + (t * 2.0).sin() * 0.15);
                let halo_r = so.visual_radius
                    * so.halo_radius_multiplier
                    * (0.94 + 0.08 * (t * 6.0).sin());
                tf.scale = Vec3::splat(halo_r);
            } else {
                tf.rotation = Quat::from_rotation_y(t * 1.9);
                let pulse_s = so.visual_radius * (0.95 + 0.08 * (t * 7.5).sin());
                tf.scale = Vec3::splat(pulse_s);
            }
            if let Some(mut mat) = orb_mats.get_mut(&vis.mat_handle) {
                mat.uniforms.params.x = t;
                mat.uniforms.params.y = rem_ratio;
            }
        } else {
            if pool.free_soul_orb_mats.len() < 64 {
                pool.free_soul_orb_mats.push(vis.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }

    let core_col = Vec4::new(so.core_color_rgb.0, so.core_color_rgb.1, so.core_color_rgb.2, 1.0);
    let rim_col = Vec4::new(so.rim_color_rgb.0, so.rim_color_rgb.1, so.rim_color_rgb.2, 1.0);

    for orb in &orbs_res.0 {
        if present_ids.contains(&orb.id) {
            continue;
        }
        let rem_ratio = (orb.remaining_secs / orb.total_secs.max(0.01)).clamp(0.0, 1.0);

        let core_uniforms = SoulOrbUniforms {
            core_color: core_col,
            rim_color: rim_col,
            params: Vec4::new(t, rem_ratio, 0.0, so.glow_intensity),
        };
        let core_mat = if let Some(reused) = pool.free_soul_orb_mats.pop() {
            if let Some(mut m) = orb_mats.get_mut(&reused) {
                m.uniforms = core_uniforms;
            }
            reused
        } else {
            orb_mats.add(SoulOrbMaterial { uniforms: core_uniforms })
        };
        commands.spawn((
            SoulOrbVisual {
                orb_id: orb.id,
                is_halo: false,
                mat_handle: core_mat.clone(),
            },
            Mesh3d(sphere_mesh.clone()),
            MeshMaterial3d(core_mat),
            Transform::from_translation(orb.pos).with_scale(Vec3::splat(so.visual_radius)),
            NotShadowCaster,
        ));

        let halo_uniforms = SoulOrbUniforms {
            core_color: core_col,
            rim_color: rim_col,
            params: Vec4::new(t, rem_ratio, 1.0, so.glow_intensity),
        };
        let halo_mat = if let Some(reused) = pool.free_soul_orb_mats.pop() {
            if let Some(mut m) = orb_mats.get_mut(&reused) {
                m.uniforms = halo_uniforms;
            }
            reused
        } else {
            orb_mats.add(SoulOrbMaterial { uniforms: halo_uniforms })
        };
        commands.spawn((
            SoulOrbVisual {
                orb_id: orb.id,
                is_halo: true,
                mat_handle: halo_mat.clone(),
            },
            Mesh3d(halo_mesh.clone()),
            MeshMaterial3d(halo_mat),
            Transform::from_translation(orb.pos)
                .with_scale(Vec3::splat(so.visual_radius * so.halo_radius_multiplier)),
            NotShadowCaster,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn update_soul_orb_burst_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<GameConfig>,
    mut queue: ResMut<SoulOrbBurstVfxQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut burst_mats: ResMut<Assets<SoulOrbBurstMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut particles_q: Query<(Entity, &mut Transform, &mut SoulOrbBurstParticle)>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<Mesh>)>>,
    mut rng_seed: Local<u32>,
) {
    const MAX_ACTIVE_BURST_PARTICLES: usize = 48;
    const SHARD_MAT_BUCKETS: usize = 4;

    let dt = time.delta_secs();
    let so = &config.creeps.soul_orb;

    let (sphere_mesh, ring_mesh, shard_mesh) = cached_meshes
        .get_or_insert_with(|| {
            (
                meshes.add(Sphere::new(1.0).mesh().uv(14, 10)),
                meshes.add(Plane3d::default().mesh().size(2.0, 2.0)),
                meshes.add(Cuboid::new(0.08, 0.08, 0.34)),
            )
        })
        .clone();

    if *rng_seed == 0 {
        *rng_seed = 0x5A17_9C3B;
    }
    let mut next_f = || -> f32 {
        let mut x = *rng_seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *rng_seed = x;
        (x as f32) / (u32::MAX as f32)
    };

    let mut active_count = particles_q.iter().count();

    for (pos, denied) in queue.0.drain(..) {
        if active_count >= MAX_ACTIVE_BURST_PARTICLES {
            continue;
        }
        let primary_rgb = if denied {
            so.deny_burst_color_rgb
        } else {
            so.claim_burst_color_rgb
        };
        let core_rgb = if denied {
            (1.0, 0.78, 0.85)
        } else {
            so.core_color_rgb
        };
        let p_vec = Vec4::new(primary_rgb.0, primary_rgb.1, primary_rgb.2, 1.0);
        let c_vec = Vec4::new(core_rgb.0, core_rgb.1, core_rgb.2, 1.0);
        let dur = so.burst_duration_secs;
        let glow = so.glow_intensity * 1.25;

        let mut acquire_burst_mat = |mode: f32, seed: f32| -> Handle<SoulOrbBurstMaterial> {
            let uniforms = SoulOrbBurstUniforms {
                color_primary: p_vec,
                color_core: c_vec,
                params: Vec4::new(0.0, mode, glow, seed),
            };
            if let Some(reused) = pool.free_soul_orb_burst_mats.pop() {
                if let Some(mut m) = burst_mats.get_mut(&reused) {
                    m.uniforms = uniforms;
                }
                reused
            } else {
                burst_mats.add(SoulOrbBurstMaterial { uniforms })
            }
        };

        let core_seed = next_f();
        let core_mat = acquire_burst_mat(0.0, core_seed);
        active_count += 1;
        commands.spawn((
            Mesh3d(sphere_mesh.clone()),
            MeshMaterial3d(core_mat.clone()),
            Transform::from_translation(pos).with_scale(Vec3::splat(so.visual_radius * 0.9)),
            NotShadowCaster,
            SoulOrbBurstParticle {
                timer: Timer::from_seconds(dur * 0.72, TimerMode::Once),
                vel: Vec3::ZERO,
                gravity: 0.0,
                drag: 0.0,
                start_scale: Vec3::splat(so.visual_radius * 0.9),
                end_scale: Vec3::splat(so.visual_radius * 3.8),
                mode: 0.0,
                glow,
                seed: core_seed,
                stretch_along_vel: false,
                mat_handle: core_mat,
                owns_mat: true,
            },
        ));

        for ring_rot in [
            Quat::from_rotation_x(0.25),
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_y(0.6),
        ] {
            let r_seed = next_f();
            let ring_mat = acquire_burst_mat(1.0, r_seed);
            active_count += 1;
            commands.spawn((
                Mesh3d(ring_mesh.clone()),
                MeshMaterial3d(ring_mat.clone()),
                Transform::from_translation(pos)
                    .with_rotation(ring_rot)
                    .with_scale(Vec3::splat(so.visual_radius * 1.2)),
                NotShadowCaster,
                SoulOrbBurstParticle {
                    timer: Timer::from_seconds(dur * 0.85, TimerMode::Once),
                    vel: Vec3::ZERO,
                    gravity: 0.0,
                    drag: 0.0,
                    start_scale: Vec3::splat(so.visual_radius * 1.1),
                    end_scale: Vec3::splat(so.visual_radius * 5.2),
                    mode: 1.0,
                    glow,
                    seed: r_seed,
                    stretch_along_vel: false,
                    mat_handle: ring_mat,
                    owns_mat: true,
                },
            ));
        }

        // اشتراک ۴ متریال Poolشده بین ذرات انفجار به جای ۲۴ تخصیص جداگانه GPU در هر گوی
        let remaining_budget = MAX_ACTIVE_BURST_PARTICLES.saturating_sub(active_count);
        let shard_count = (so.burst_particle_count as usize).min(10).min(remaining_budget);
        if shard_count > 0 {
            let bucket_count = SHARD_MAT_BUCKETS.min(shard_count);
            let mut bucket_mats: Vec<(Handle<SoulOrbBurstMaterial>, f32, f32)> = Vec::with_capacity(bucket_count);
            for b in 0..bucket_count {
                let b_seed = next_f();
                let b_dur = dur * (0.72 + (b as f32 / bucket_count.max(1) as f32) * 0.38);
                let b_mat = acquire_burst_mat(2.0, b_seed);
                bucket_mats.push((b_mat, b_seed, b_dur));
            }
            let speed_span = (so.burst_particle_speed_max - so.burst_particle_speed_min).max(0.1);
            for idx in 0..shard_count {
                let b = idx % bucket_count;
                let (ref shard_mat, p_seed, p_dur) = bucket_mats[b];
                let owns_mat = idx < bucket_count;
                let theta = next_f() * std::f32::consts::TAU;
                let z = next_f() * 2.0 - 1.0;
                let r_xy = (1.0 - z * z).max(0.0).sqrt();
                let dir = Vec3::new(r_xy * theta.cos(), z * 0.85 + 0.35, r_xy * theta.sin())
                    .normalize_or_zero();
                let spd = so.burst_particle_speed_min + next_f() * speed_span;
                let p_scale = 0.75 + next_f() * 0.95;
                let mut tf = Transform::from_translation(pos + dir * (so.visual_radius * 0.45));
                if dir.length_squared() > 0.001 {
                    tf.look_to(dir, Vec3::Y);
                }
                tf.scale = Vec3::splat(p_scale);
                active_count += 1;
                commands.spawn((
                    Mesh3d(shard_mesh.clone()),
                    MeshMaterial3d(shard_mat.clone()),
                    tf,
                    NotShadowCaster,
                    SoulOrbBurstParticle {
                        timer: Timer::from_seconds(p_dur, TimerMode::Once),
                        vel: dir * spd,
                        gravity: so.burst_particle_gravity,
                        drag: 2.2,
                        start_scale: Vec3::splat(p_scale),
                        end_scale: Vec3::splat(0.05),
                        mode: 2.0,
                        glow,
                        seed: p_seed,
                        stretch_along_vel: true,
                        mat_handle: shard_mat.clone(),
                        owns_mat,
                    },
                ));
            }
        }
    }

    for (ent, mut tf, mut p) in &mut particles_q {
        p.timer.tick(time.delta());
        if p.timer.is_finished() {
            if p.owns_mat && pool.free_soul_orb_burst_mats.len() < 96 {
                pool.free_soul_orb_burst_mats.push(p.mat_handle.clone());
            }
            safe_despawn(&mut commands, ent);
            continue;
        }
        let frac = p.timer.fraction();
        let ease = 1.0 - (1.0 - frac).powi(2);
        p.vel.y -= p.gravity * dt;
        if p.drag > 0.0 {
            let damp = (-p.drag * dt).exp();
            p.vel *= damp;
        }
        tf.translation += p.vel * dt;
        tf.scale = p.start_scale.lerp(p.end_scale, ease);
        if p.stretch_along_vel && p.vel.length_squared() > 0.04 {
            tf.look_to(p.vel.normalize(), Vec3::Y);
        }
        if p.owns_mat {
            if let Some(mut mat) = burst_mats.get_mut(&p.mat_handle) {
                mat.uniforms.params = Vec4::new(frac, p.mode, p.glow, p.seed);
            }
        }
    }
}

/// ساخت مش سه‌بعدی کامل برای یک منطقه پستی یا بلندی چندضلعی (ElevationZoneDef):
/// شامل سطح بالایی/کف با مثلث‌بندی Ear-Clipping و دیواره‌های عمودی صخره‌ای در اطراف تمام اضلاع
pub fn build_elevation_zone_mesh(
    zone: &moba_shared::ElevationZoneDef,
    canyon: &moba_shared::CanyonConfig,
    biome: &moba_shared::MapBiomeConfig,
) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let n = zone.vertices.len();
    if n < 3 {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        m.insert_indices(Indices::U32(indices));
        return m;
    }

    let elev = zone.elevation;
    let tc = zone.top_color_rgb;
    let wc = zone.wall_color_rgb;

    // هم‌رنگ‌سازی خودکار سطح زمین بلندی با بایوم هر دو طرف رودخانه (سمت چپ سبز، سمت راست قرمز/پاییزی)
    let sample_biome_ground_rgb = |x: f32, z: f32| -> (f32, f32, f32, f32) {
        let signed_side = moba_shared::canyon_river_side_signed(canyon, x, z);
        let autumn_t = ((-signed_side / biome.river_transition_width.max(0.1)) * 0.5 + 0.5).clamp(0.0, 1.0);
        let n_scale = biome.ground_noise_scale;
        let patch_n = biome_fbm_2d(x * n_scale, z * n_scale);
        let detail_n = biome_fbm_2d(x * n_scale * 2.7 + 19.3, z * n_scale * 2.7 - 11.7);
        let hl_w = (detail_n - 0.52).max(0.0) * 1.45;

        let lp = biome.left_ground_primary_rgb;
        let ls = biome.left_ground_secondary_rgb;
        let lh = biome.left_ground_highlight_rgb;
        let left_r = lp.0 * (1.0 - patch_n) + ls.0 * patch_n;
        let left_g = lp.1 * (1.0 - patch_n) + ls.1 * patch_n;
        let left_b = lp.2 * (1.0 - patch_n) + ls.2 * patch_n;
        let left_rgb = (
            (left_r + (lh.0 - left_r) * hl_w).clamp(0.0, 1.0),
            (left_g + (lh.1 - left_g) * hl_w).clamp(0.0, 1.0),
            (left_b + (lh.2 - left_b) * hl_w).clamp(0.0, 1.0),
        );

        let rp = biome.right_ground_primary_rgb;
        let rs = biome.right_ground_secondary_rgb;
        let rh = biome.right_ground_highlight_rgb;
        let right_r = rp.0 * (1.0 - patch_n) + rs.0 * patch_n;
        let right_g = rp.1 * (1.0 - patch_n) + rs.1 * patch_n;
        let right_b = rp.2 * (1.0 - patch_n) + rs.2 * patch_n;
        let right_rgb = (
            (right_r + (rh.0 - right_r) * hl_w).clamp(0.0, 1.0),
            (right_g + (rh.1 - right_g) * hl_w).clamp(0.0, 1.0),
            (right_b + (rh.2 - right_b) * hl_w).clamp(0.0, 1.0),
        );

        (
            left_rgb.0 * (1.0 - autumn_t) + right_rgb.0 * autumn_t,
            left_rgb.1 * (1.0 - autumn_t) + right_rgb.1 * autumn_t,
            left_rgb.2 * (1.0 - autumn_t) + right_rgb.2 * autumn_t,
            autumn_t,
        )
    };

    // ۱. ساخت سطح بالایی (یا کف گودی) با مثلث‌بندی دقیق چندضلعی
    let tris = moba_shared::triangulate_polygon_xz(&zone.vertices);
    let base_cap_idx = positions.len() as u32;
    for &(vx, vz) in &zone.vertices {
        let (br, bg, bb, autumn_t) = sample_biome_ground_rgb(vx, vz);
        let col = if elev >= 0.0 {
            Color::srgb(br, bg, bb).to_linear().to_f32_array()
        } else {
            let n_val = biome_fbm_2d(vx * 0.08, vz * 0.08) * 0.08 - 0.04;
            let warm_shift = autumn_t * 0.08;
            Color::srgb(
                (tc.0 + warm_shift + n_val).clamp(0.0, 1.0),
                (tc.1 - warm_shift * 0.25 + n_val).clamp(0.0, 1.0),
                (tc.2 - warm_shift * 0.45 + n_val).clamp(0.0, 1.0),
            )
            .to_linear()
            .to_f32_array()
        };
        positions.push([vx, elev, vz]);
        normals.push([0.0, 1.0, 0.0]);
        uvs.push([vx * 0.1, vz * 0.1]);
        colors.push(col);
    }
    for [a, b, c] in tris {
        indices.extend_from_slice(&[
            base_cap_idx + a as u32,
            base_cap_idx + b as u32,
            base_cap_idx + c as u32,
        ]);
    }

    // ۲. ساخت دیواره‌های عمودی اطراف هر ضلع چندضلعی
    if elev.abs() > 0.02 {
        let mut signed_area = 0.0_f32;
        for i in 0..n {
            let (x0, z0) = zone.vertices[i];
            let (x1, z1) = zone.vertices[(i + 1) % n];
            signed_area += x0 * z1 - x1 * z0;
        }
        let y_top = elev.max(0.0);
        let y_bot = elev.min(0.0);
        let is_elevated = elev > 0.0;

        for i in 0..n {
            let (ax, az) = zone.vertices[i];
            let (bx, bz) = zone.vertices[(i + 1) % n];
            let ex = bx - ax;
            let ez = bz - az;
            let edge_len = (ex * ex + ez * ez).sqrt();
            if edge_len < 1e-4 {
                continue;
            }
            let mid_x = (ax + bx) * 0.5;
            let mid_z = (az + bz) * 0.5;
            let signed_side = moba_shared::canyon_river_side_signed(canyon, mid_x, mid_z);
            let autumn_t = ((-signed_side / biome.river_transition_width.max(0.1)) * 0.5 + 0.5).clamp(0.0, 1.0);
            let warm_shift = autumn_t * 0.06;

            let top_wall_col = Color::srgb(
                (wc.0 * 1.08 + warm_shift).clamp(0.0, 1.0),
                (wc.1 * 1.08 - warm_shift * 0.25).clamp(0.0, 1.0),
                (wc.2 * 1.08 - warm_shift * 0.50).clamp(0.0, 1.0),
            )
            .to_linear()
            .to_f32_array();
            let bot_wall_col = Color::srgb(
                (wc.0 * 0.68 + warm_shift * 0.7).clamp(0.0, 1.0),
                (wc.1 * 0.68 - warm_shift * 0.20).clamp(0.0, 1.0),
                (wc.2 * 0.68 - warm_shift * 0.40).clamp(0.0, 1.0),
            )
            .to_linear()
            .to_f32_array();

            // نرمال عمودیِ رو به بیرون برای بلندی، و رو به داخل برای گودی
            let mut out_n = if signed_area >= 0.0 {
                Vec3::new(ez, 0.0, -ex).normalize_or_zero()
            } else {
                Vec3::new(-ez, 0.0, ex).normalize_or_zero()
            };
            if !is_elevated {
                out_n = -out_n;
            }
            let p_ta = Vec3::new(ax, y_top, az);
            let p_tb = Vec3::new(bx, y_top, bz);
            let p_ba = Vec3::new(ax, y_bot, az);
            let p_bb = Vec3::new(bx, y_bot, bz);

            // تضمین جهت CCW رو به نرمال out_n
            let (va, vb, vc, vd) = if (p_ba - p_ta).cross(p_tb - p_ta).dot(out_n) >= 0.0 {
                (p_ta, p_ba, p_bb, p_tb)
            } else {
                (p_tb, p_bb, p_ba, p_ta)
            };
            let n_arr = [out_n.x, out_n.y, out_n.z];
            let base = positions.len() as u32;
            positions.extend_from_slice(&[va.to_array(), vb.to_array(), vc.to_array(), vd.to_array()]);
            normals.extend_from_slice(&[n_arr; 4]);
            uvs.extend_from_slice(&[[0.0, 1.0], [0.0, 0.0], [edge_len * 0.25, 0.0], [edge_len * 0.25, 1.0]]);
            colors.extend_from_slice(&[top_wall_col, bot_wall_col, bot_wall_col, top_wall_col]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// ساخت مش سه‌بعدی پله سنگی با تعداد پله دلخواه و بدنه توپر برای آبجکت پله (CustomStairDef)
/// مبدأ محلی (0, 0, 0) مرکز کف پله است و جهت صعود به سمت +Z می‌باشد.
pub fn build_custom_stair_mesh(stair: &moba_shared::CustomStairDef) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let w = stair.width.max(0.2);
    let h = stair.height.max(0.05);
    let l = stair.length.max(0.2);
    let steps = stair.step_count.clamp(2, 48);
    let c = stair.color_rgb;
    let tread_col = Color::srgb(
        (c.0 * 1.08).clamp(0.0, 1.0),
        (c.1 * 1.08).clamp(0.0, 1.0),
        (c.2 * 1.08).clamp(0.0, 1.0),
    )
    .to_linear()
    .to_f32_array();
    let riser_col = Color::srgb(
        (c.0 * 0.78).clamp(0.0, 1.0),
        (c.1 * 0.78).clamp(0.0, 1.0),
        (c.2 * 0.78).clamp(0.0, 1.0),
    )
    .to_linear()
    .to_f32_array();
    let side_col = Color::srgb(
        (c.0 * 0.68).clamp(0.0, 1.0),
        (c.1 * 0.68).clamp(0.0, 1.0),
        (c.2 * 0.68).clamp(0.0, 1.0),
    )
    .to_linear()
    .to_f32_array();

    let mut push_quad = |a: [f32; 3], b: [f32; 3], c_p: [f32; 3], d: [f32; 3], n: [f32; 3], col: [f32; 4]| {
        let base = positions.len() as u32;
        positions.extend_from_slice(&[a, b, c_p, d]);
        normals.extend_from_slice(&[n; 4]);
        uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        colors.extend_from_slice(&[col; 4]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    let hw = w * 0.5;
    let hl = l * 0.5;
    let dz = l / (steps as f32);
    let dy = h / (steps as f32);

    for i in 0..steps {
        let z0 = -hl + (i as f32) * dz;
        let z1 = z0 + dz;
        let y_bot = (i as f32) * dy;
        let y_top = y_bot + dy;

        // پیشانی عمودی پله (رو به -Z)
        push_quad(
            [-hw, y_bot, z0],
            [hw, y_bot, z0],
            [hw, y_top, z0],
            [-hw, y_top, z0],
            [0.0, 0.0, -1.0],
            riser_col,
        );
        // کف افقی پله (رو به +Y)
        push_quad(
            [-hw, y_top, z0],
            [-hw, y_top, z1],
            [hw, y_top, z1],
            [hw, y_top, z0],
            [0.0, 1.0, 0.0],
            tread_col,
        );
        // دیواره سمت چپ (-X) تا کف y = 0
        push_quad(
            [-hw, 0.0, z0],
            [-hw, y_top, z0],
            [-hw, y_top, z1],
            [-hw, 0.0, z1],
            [-1.0, 0.0, 0.0],
            side_col,
        );
        // دیواره سمت راست (+X) تا کف y = 0
        push_quad(
            [hw, 0.0, z1],
            [hw, y_top, z1],
            [hw, y_top, z0],
            [hw, 0.0, z0],
            [1.0, 0.0, 0.0],
            side_col,
        );
    }

    // دیواره پشت پله (+Z)
    push_quad(
        [-hw, 0.0, hl],
        [-hw, h, hl],
        [hw, h, hl],
        [hw, 0.0, hl],
        [0.0, 0.0, 1.0],
        side_col,
    );

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// =============================================================================
// سیستم VFX شیدر WESL برای پیستول Swarm Puppeteer (Override Dart) و پیستول Eclipse (Blackout Dart)
// قابل مشاهده برای همه بازیکنان (بدون هیچ‌گونه Badge یا متن)
// =============================================================================

#[derive(Component)]
struct OverrideHackHeroVfx {
    slot_index: usize,
    part: u8, // 0 = head glitch ring, 1 = ground cyber ring
}

#[derive(Component)]
struct BlackoutNearsightHeroVfx {
    slot_index: usize,
    part: u8, // 0 = eye-level eclipse shroud, 1 = ground shadow ring
}

fn sync_override_hack_and_blackout_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut hack_mats: ResMut<Assets<OverrideHackMaterial>>,
    mut blackout_mats: ResMut<Assets<BlackoutNearsightMaterial>>,
    mut hack_q: Query<
        (Entity, &OverrideHackHeroVfx, &mut Transform, &MeshMaterial3d<OverrideHackMaterial>),
        Without<BlackoutNearsightHeroVfx>,
    >,
    mut blackout_q: Query<
        (Entity, &BlackoutNearsightHeroVfx, &mut Transform, &MeshMaterial3d<BlackoutNearsightMaterial>),
        Without<OverrideHackHeroVfx>,
    >,
    cam_q: Query<&GlobalTransform, With<Camera3d>>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<Mesh>, Handle<Mesh>)>>,
) {
    let (hack_torus_mesh, hack_ground_mesh, blackout_eye_mesh, blackout_ground_mesh) =
        cached_meshes.get_or_insert_with(|| {
            (
                meshes.add(Torus::new(0.36, 0.56).mesh().minor_resolution(12).major_resolution(28)),
                meshes.add(Plane3d::default().mesh().size(1.95, 1.95)),
                meshes.add(Plane3d::default().mesh().size(1.15, 1.15)),
                meshes.add(Plane3d::default().mesh().size(2.15, 2.15)),
            )
        });
    let hack_torus_mesh = hack_torus_mesh.clone();
    let hack_ground_mesh = hack_ground_mesh.clone();
    let blackout_eye_mesh = blackout_eye_mesh.clone();
    let blackout_ground_mesh = blackout_ground_mesh.clone();
    let t = time.elapsed_secs();
    let cam_rot = cam_q.iter().next().map(|gt| gt.to_scale_rotation_translation().1);

    // --- ۱. Override Dart (Swarm Puppeteer — Aim Hacked Glitch Halo + Ground Ring) ---
    let mut existing_hack: Vec<(usize, u8)> = Vec::new();
    for (ent, vfx, mut tf, mat_h) in &mut hack_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        if !hero_opt.is_some_and(|h| !h.is_dead && h.is_aim_hacked) {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_hack.push((vfx.slot_index, vfx.part));
        if vfx.part == 0 {
            let jitter_x = (t * 37.0 + h.slot_index as f32).sin() * 0.06;
            let jitter_z = (t * 43.0 + h.slot_index as f32).cos() * 0.06;
            tf.translation = h.pos + Vec3::new(jitter_x, 1.62 * h.hero_scale, jitter_z);
            tf.rotation = Quat::from_rotation_y(t * 5.2) * Quat::from_rotation_z((t * 14.0).sin() * 0.18);
            tf.scale = Vec3::splat(h.hero_scale);
        } else {
            tf.translation = h.pos + Vec3::Y * 0.08;
            tf.rotation = Quat::from_rotation_y(-t * 3.4);
            tf.scale = Vec3::splat(h.hero_scale);
        }
        if let Some(mut mat) = hack_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
        }
    }

    for h in &sync.heroes {
        if h.is_dead || !h.is_aim_hacked {
            continue;
        }
        if !existing_hack.contains(&(h.slot_index, 0)) {
            let mat = hack_mats.add(OverrideHackMaterial {
                uniforms: OverrideHackUniforms {
                    params: Vec4::new(t, 0.0, 1.0, 0.0),
                    primary_color: Vec4::new(0.95, 0.18, 1.0, 1.0),
                    glitch_color: Vec4::new(0.14, 0.96, 1.0, 1.0),
                },
            });
            commands.spawn((
                OverrideHackHeroVfx { slot_index: h.slot_index, part: 0 },
                Mesh3d(hack_torus_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (1.62 * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
        if !existing_hack.contains(&(h.slot_index, 1)) {
            let mat = hack_mats.add(OverrideHackMaterial {
                uniforms: OverrideHackUniforms {
                    params: Vec4::new(t, 1.0, 1.0, 0.0),
                    primary_color: Vec4::new(0.95, 0.18, 1.0, 1.0),
                    glitch_color: Vec4::new(0.14, 0.96, 1.0, 1.0),
                },
            });
            commands.spawn((
                OverrideHackHeroVfx { slot_index: h.slot_index, part: 1 },
                Mesh3d(hack_ground_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * 0.08)
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
    }

    // --- ۲. Blackout Dart (Eclipse — Nearsight Eclipse Blindfold Billboard + Umbral Ground Ring) ---
    let mut existing_blackout: Vec<(usize, u8)> = Vec::new();
    for (ent, vfx, mut tf, mat_h) in &mut blackout_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        if !hero_opt.is_some_and(|h| !h.is_dead && h.is_nearsighted) {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let Some(h) = hero_opt else { continue; };
        existing_blackout.push((vfx.slot_index, vfx.part));
        if vfx.part == 0 {
            let bob = (t * 3.2 + h.slot_index as f32).sin() * 0.06;
            tf.translation = h.pos + Vec3::Y * (1.92 * h.hero_scale + bob);
            if let Some(cr) = cam_rot {
                tf.rotation = cr * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            }
            tf.scale = Vec3::splat(h.hero_scale);
        } else {
            tf.translation = h.pos + Vec3::Y * 0.07;
            tf.rotation = Quat::from_rotation_y(t * 1.4);
            tf.scale = Vec3::splat(h.hero_scale);
        }
        if let Some(mut mat) = blackout_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
        }
    }

    for h in &sync.heroes {
        if h.is_dead || !h.is_nearsighted {
            continue;
        }
        if !existing_blackout.contains(&(h.slot_index, 0)) {
            let mat = blackout_mats.add(BlackoutNearsightMaterial {
                uniforms: BlackoutNearsightUniforms {
                    params: Vec4::new(t, 0.0, 1.0, 0.0),
                    void_color: Vec4::new(0.04, 0.02, 0.10, 1.0),
                    corona_color: Vec4::new(0.68, 0.34, 1.0, 1.0),
                },
            });
            let mut tf = Transform::from_translation(h.pos + Vec3::Y * (1.92 * h.hero_scale))
                .with_scale(Vec3::splat(h.hero_scale));
            if let Some(cr) = cam_rot {
                tf.rotation = cr * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            }
            commands.spawn((
                BlackoutNearsightHeroVfx { slot_index: h.slot_index, part: 0 },
                Mesh3d(blackout_eye_mesh.clone()),
                MeshMaterial3d(mat),
                tf,
                NotShadowCaster,
            ));
        }
        if !existing_blackout.contains(&(h.slot_index, 1)) {
            let mat = blackout_mats.add(BlackoutNearsightMaterial {
                uniforms: BlackoutNearsightUniforms {
                    params: Vec4::new(t, 1.0, 1.0, 0.0),
                    void_color: Vec4::new(0.04, 0.02, 0.10, 1.0),
                    corona_color: Vec4::new(0.68, 0.34, 1.0, 1.0),
                },
            });
            commands.spawn((
                BlackoutNearsightHeroVfx { slot_index: h.slot_index, part: 1 },
                Mesh3d(blackout_ground_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * 0.07)
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
    }
}


// =============================================================================
// سیستم آتش و هیزم مرکزی کمپ‌های جنگل (با یک فایل شیدر یکپارچه vfx_camp_bonfire.wesl)
// =============================================================================

#[derive(Resource, Default)]
struct CampBonfireMaterials {
    logs_mat: Option<Handle<CampBonfireSolidMaterial>>,
    ember_mat: Option<Handle<CampBonfireVfxMaterial>>,
    flame_mat: Option<Handle<CampBonfireVfxMaterial>>,
    smoke_mat: Option<Handle<CampBonfireVfxMaterial>>,
}

#[derive(Component)]
struct CampBonfireLight {
    base_intensity: f32,
    phase: f32,
}

fn build_camp_bonfire_crossed_quads_mesh(
    width: f32,
    height: f32,
    y_offset: f32,
    plane_count: usize,
) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let n = plane_count.max(1);
    let half_w = width * 0.5;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(n * 4);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(n * 4);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(n * 4);
    let mut indices: Vec<u32> = Vec::with_capacity(n * 12);

    for i in 0..n {
        let angle = (i as f32) * (std::f32::consts::PI / n as f32);
        let dx = angle.cos() * half_w;
        let dz = angle.sin() * half_w;
        let nx = -angle.sin();
        let nz = angle.cos();
        let base = (i * 4) as u32;

        positions.push([-dx, y_offset, -dz]);
        positions.push([dx, y_offset, dz]);
        positions.push([dx, y_offset + height, dz]);
        positions.push([-dx, y_offset + height, -dz]);

        for _ in 0..4 {
            normals.push([nx, 0.0, nz]);
        }

        uvs.push([0.0, 0.0]);
        uvs.push([1.0, 0.0]);
        uvs.push([1.0, 1.0]);
        uvs.push([0.0, 1.0]);

        // دوطرفه تا از هر زاویه دوربین کاملاً قابل مشاهده باشد
        indices.extend_from_slice(&[
            base, base + 1, base + 2,
            base, base + 2, base + 3,
            base, base + 2, base + 1,
            base, base + 3, base + 2,
        ]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn init_camp_bonfires_system(
    mut commands: Commands,
    config: Res<GameConfig>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut solid_mats: ResMut<Assets<CampBonfireSolidMaterial>>,
    mut vfx_mats: ResMut<Assets<CampBonfireVfxMaterial>>,
    mut bonfire_mats: ResMut<CampBonfireMaterials>,
) {
    if config.neutral_camps.camps.is_empty() {
        return;
    }

    let core_color = Vec4::new(1.0, 0.88, 0.42, 1.0);
    let edge_color = Vec4::new(1.0, 0.28, 0.04, 1.0);
    let smoke_color = Vec4::new(0.24, 0.22, 0.22, 1.0);

    let logs_mat = solid_mats.add(CampBonfireSolidMaterial {
        uniforms: CampBonfireUniforms {
            params: Vec4::new(0.0, 0.0, 1.0, 0.0),
            core_color,
            edge_color,
            smoke_color,
        },
    });
    let ember_mat = vfx_mats.add(CampBonfireVfxMaterial {
        uniforms: CampBonfireUniforms {
            params: Vec4::new(0.0, 1.0, 1.0, 0.0),
            core_color,
            edge_color,
            smoke_color,
        },
    });
    let flame_mat = vfx_mats.add(CampBonfireVfxMaterial {
        uniforms: CampBonfireUniforms {
            params: Vec4::new(0.0, 2.0, 1.0, 0.0),
            core_color,
            edge_color,
            smoke_color,
        },
    });
    let smoke_mat = vfx_mats.add(CampBonfireVfxMaterial {
        uniforms: CampBonfireUniforms {
            params: Vec4::new(0.0, 3.0, 1.0, 0.0),
            core_color,
            edge_color,
            smoke_color,
        },
    });

    bonfire_mats.logs_mat = Some(logs_mat.clone());
    bonfire_mats.ember_mat = Some(ember_mat.clone());
    bonfire_mats.flame_mat = Some(flame_mat.clone());
    bonfire_mats.smoke_mat = Some(smoke_mat.clone());

    let log_mesh = meshes.add(Cylinder::new(0.085, 1.18));
    let ember_bed_mesh = meshes.add(Plane3d::default().mesh().size(1.65, 1.65));
    let flame_mesh = meshes.add(build_camp_bonfire_crossed_quads_mesh(1.18, 1.55, 0.08, 3));
    let smoke_mesh = meshes.add(build_camp_bonfire_crossed_quads_mesh(1.55, 2.85, 0.85, 3));

    for (idx, camp) in config.neutral_camps.camps.iter().enumerate() {
        let center = Vec3::new(camp.center.0, camp.center.1, camp.center.2);
        let is_roshan = camp.id == "camp_roshan_pit"
            || moba_shared::is_point_in_roshan_pit_circle(
                &config.map.roshan_pit,
                center.x,
                center.z,
                config.map.roshan_pit.outer_radius,
            );
        if is_roshan {
            continue;
        }
        let s = 1.0_f32;
        let base_yaw = (idx as f32) * 1.17;

        // ۱. بستر خاکستر و اخگر گداخته
        commands.spawn((
            Mesh3d(ember_bed_mesh.clone()),
            MeshMaterial3d(ember_mat.clone()),
            Transform::from_translation(center + Vec3::Y * 0.035)
                .with_rotation(Quat::from_rotation_y(base_yaw))
                .with_scale(Vec3::splat(s)),
            NotShadowCaster,
        ));

        // ۲. شش عدد هیزم متقاطع و چیدمان هرم آتش‌دان (۳ هیزم کف + ۳ هیزم اریب)
        for j in 0..3 {
            let ang = base_yaw + (j as f32) * (std::f32::consts::TAU / 3.0);
            let rot = Quat::from_rotation_y(ang) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 - 0.14);
            let offset = Vec3::new(ang.cos() * 0.14 * s, 0.09 * s, ang.sin() * 0.14 * s);
            commands.spawn((
                Mesh3d(log_mesh.clone()),
                MeshMaterial3d(logs_mat.clone()),
                Transform::from_translation(center + offset)
                    .with_rotation(rot)
                    .with_scale(Vec3::splat(s)),
                NotShadowCaster,
            ));
        }
        for j in 0..3 {
            let ang = base_yaw + 0.52 + (j as f32) * (std::f32::consts::TAU / 3.0);
            let rot = Quat::from_rotation_y(ang) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 - 0.44);
            let offset = Vec3::new(ang.cos() * 0.18 * s, 0.24 * s, ang.sin() * 0.18 * s);
            commands.spawn((
                Mesh3d(log_mesh.clone()),
                MeshMaterial3d(logs_mat.clone()),
                Transform::from_translation(center + offset)
                    .with_rotation(rot)
                    .with_scale(Vec3::new(0.88 * s, 0.92 * s, 0.88 * s)),
                NotShadowCaster,
            ));
        }

        // ۳. شعله آتش حجمی (سه صفحه متقاطع دوطرفه با شیدر FBM)
        commands.spawn((
            Mesh3d(flame_mesh.clone()),
            MeshMaterial3d(flame_mat.clone()),
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(base_yaw * 0.7))
                .with_scale(Vec3::splat(s)),
            NotShadowCaster,
        ));

        // ۴. ستون دود نرم بالارونده بالای آتش
        commands.spawn((
            Mesh3d(smoke_mesh.clone()),
            MeshMaterial3d(smoke_mat.clone()),
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(base_yaw * 0.5 + 0.35))
                .with_scale(Vec3::splat(s)),
            NotShadowCaster,
        ));

        // ۵. نور گرم و سوسوزن آتش کمپ
        let base_intensity = 65_000.0_f32;
        commands.spawn((
            CampBonfireLight {
                base_intensity,
                phase: (idx as f32) * 2.31,
            },
            PointLight {
                color: Color::srgb(1.0, 0.54, 0.16),
                intensity: base_intensity,
                range: 8.5,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(center + Vec3::Y * (0.85 * s)),
        ));
    }
}

fn update_camp_bonfire_vfx_system(
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    bonfire_mats: Res<CampBonfireMaterials>,
    mut solid_mats: ResMut<Assets<CampBonfireSolidMaterial>>,
    mut vfx_mats: ResMut<Assets<CampBonfireVfxMaterial>>,
    cam_q: Query<&GlobalTransform, With<Camera3d>>,
    mut lights_q: Query<(&CampBonfireLight, &GlobalTransform, &mut PointLight, &mut Visibility)>,
) {
    let t = time.elapsed_secs();

    if let Some(h) = &bonfire_mats.logs_mat {
        if let Some(mut m) = solid_mats.get_mut(h) {
            m.uniforms.params.x = t;
        }
    }
    for opt in [&bonfire_mats.ember_mat, &bonfire_mats.flame_mat, &bonfire_mats.smoke_mat] {
        if let Some(h) = opt {
            if let Some(mut m) = vfx_mats.get_mut(h) {
                m.uniforms.params.x = t;
            }
        }
    }

    // حذف نورهای کمپ‌های دور از مرکز قاب دوربین (Distance Culling متقارن از کانفیگ)
    let cam_focus_opt = cam_q.iter().next().map(|gt| {
        let cp = gt.translation();
        Vec2::new(cp.x - config.camera.offset.0, cp.z - config.camera.offset.2)
    });
    let camp_cull_d = config.performance.camp_light_cull_distance;
    let camp_light_cull_dist_sq = camp_cull_d * camp_cull_d;

    for (cfg, gtf, mut light, mut vis) in &mut lights_q {
        let in_range = cam_focus_opt.map_or(true, |cf| {
            let p = gtf.translation();
            let dx = p.x - cf.x;
            let dz = p.z - cf.y;
            dx * dx + dz * dz <= camp_light_cull_dist_sq
        });
        if !in_range {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
                light.intensity = 0.0;
            }
            continue;
        }
        if *vis != Visibility::Inherited {
            *vis = Visibility::Inherited;
        }
        let flicker = 1.0
            + 0.10 * (t * 8.4 + cfg.phase).sin()
            + 0.06 * (t * 14.7 + cfg.phase * 1.7).cos();
        light.intensity = cfg.base_intensity * flicker;
    }
}


// =============================================================================
// سیستم انفجار چندلایه Turret و Barrack (WESL: آتش، موج شوک، دود حجمی، قطعات ۳بعدی فیزیکی، گودال سوخته)
// =============================================================================

#[derive(Clone, Copy, Debug)]
struct PendingStructureDestruction {
    pos: Vec3,
    is_barrack: bool,
    team_color_rgb: (f32, f32, f32),
}

#[derive(Resource, Default)]
struct StructureDestructionVfxQueue(Vec<PendingStructureDestruction>);

#[derive(Resource, Default)]
struct StructureDebrisMeshBank {
    sphere_mesh: Option<Handle<Mesh>>,
    plane_mesh: Option<Handle<Mesh>>,
    debris_variants: Vec<Handle<Mesh>>,
}

#[derive(Component)]
struct StructureDestructionSequence {
    pos: Vec3,
    scale: f32,
    is_barrack: bool,
    team_color: Vec4,
    elapsed: f32,
    stage: u8,
    rng_seed: u32,
}

#[derive(Component)]
struct StructureBlastLayerVfx {
    part: u8, // 0=fireball, 1=shockwave, 2=smoke, 4=crater
    elapsed: f32,
    duration: f32,
    start_scale: Vec3,
    end_scale: Vec3,
    velocity: Vec3,
    drag: f32,
    rot_vel: Vec3,
    mat_handle: Handle<StructureDestructionVfxMaterial>,
}

#[derive(Component)]
struct StructureDebrisChunkVfx {
    elapsed: f32,
    duration: f32,
    velocity: Vec3,
    angular_vel: Vec3,
    floor_y: f32,
    base_scale: Vec3,
    smoke_trail_cooldown: f32,
    bounces: u8,
    mat_handle: Handle<StructureDebrisMaterial>,
}

/// ساخت ۵ فرم هندسی شکسته و نامنظم برای قطعات سه‌بعدی متلاشی‌شده ساختمان
fn build_fractured_debris_mesh(variant: usize) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    // ابعاد پایه هر نوع قطعه (بلوک سنگی، ستون شکسته، صفحه زرهی، گوشه برج، بلوک سنگین)
    let (sx, sy, sz, jitter) = match variant % 5 {
        0 => (0.58, 0.42, 0.48, 0.24), // قطعه سنگ/بتن نامنظم
        1 => (0.34, 1.05, 0.36, 0.16), // ستون یا پایه شکسته
        2 => (0.95, 0.14, 0.68, 0.14), // صفحه زرهی/فولادی کنده شده
        3 => (0.72, 0.56, 0.30, 0.22), // دیواره یا تاج شکسته تاور
        _ => (0.66, 0.62, 0.58, 0.20), // بلوک سنگین سازه
    };

    // ۸ رأس مکعب با جابه‌جایی نامنظم و طبیعی برای حس شکستگی واقعی
    let base_corners = [
        Vec3::new(-0.5, -0.5, -0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(0.5, 0.5, -0.5),
        Vec3::new(-0.5, 0.5, -0.5),
        Vec3::new(-0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(-0.5, 0.5, 0.5),
    ];

    let mut seed: u32 = 0x51A7_BEEF_u32 ^ ((variant as u32 + 1).wrapping_mul(0x9E37_79B9));
    let mut corners = [Vec3::ZERO; 8];
    for (i, c) in base_corners.iter().enumerate() {
        let jx = (next_vfx_rand(&mut seed) - 0.5) * 2.0 * jitter;
        let jy = (next_vfx_rand(&mut seed) - 0.5) * 2.0 * jitter;
        let jz = (next_vfx_rand(&mut seed) - 0.5) * 2.0 * jitter;
        corners[i] = Vec3::new((c.x + jx) * sx, (c.y + jy) * sy, (c.z + jz) * sz);
    }

    let faces: [[usize; 4]; 6] = [
        [0, 3, 2, 1], // -Z
        [4, 5, 6, 7], // +Z
        [0, 4, 7, 3], // -X
        [1, 2, 6, 5], // +X
        [3, 7, 6, 2], // +Y
        [0, 1, 5, 4], // -Y
    ];

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(24);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(24);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(24);
    let mut indices: Vec<u32> = Vec::with_capacity(36);

    for f in faces {
        let p0 = corners[f[0]];
        let p1 = corners[f[1]];
        let p2 = corners[f[2]];
        let p3 = corners[f[3]];
        let nrm = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        let base = positions.len() as u32;
        for p in [p0, p1, p2, p3] {
            positions.push([p.x, p.y, p.z]);
            normals.push([nrm.x, nrm.y, nrm.z]);
        }
        uvs.push([0.0, 0.0]);
        uvs.push([1.0, 0.0]);
        uvs.push([1.0, 1.0]);
        uvs.push([0.0, 1.0]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn init_structure_debris_mesh_bank_system(
    mut meshes: ResMut<Assets<Mesh>>,
    mut bank: ResMut<StructureDebrisMeshBank>,
) {
    bank.sphere_mesh = Some(meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()));
    bank.plane_mesh = Some(meshes.add(Plane3d::default().mesh().size(1.0, 1.0)));
    bank.debris_variants = (0..5)
        .map(|v| meshes.add(build_fractured_debris_mesh(v)))
        .collect();
}

fn spawn_structure_blast_layer(
    commands: &mut Commands,
    mesh: Handle<Mesh>,
    vfx_mats: &mut Assets<StructureDestructionVfxMaterial>,
    t: f32,
    part: u8,
    seed: f32,
    pos: Vec3,
    start_scale: Vec3,
    end_scale: Vec3,
    velocity: Vec3,
    drag: f32,
    rot_vel: Vec3,
    duration: f32,
    team_color: Vec4,
) {
    let mat = vfx_mats.add(StructureDestructionVfxMaterial {
        uniforms: StructureDestructionUniforms {
            params: Vec4::new(t, part as f32, 0.0, seed),
            core_color: Vec4::new(1.0, 0.94, 0.62, 1.0),
            fire_color: Vec4::new(1.0, 0.34, 0.05, 1.0),
            team_color,
        },
    });
    commands.spawn((
        StructureBlastLayerVfx {
            part,
            elapsed: 0.0,
            duration,
            start_scale,
            end_scale,
            velocity,
            drag,
            rot_vel,
            mat_handle: mat.clone(),
        },
        Mesh3d(mesh),
        MeshMaterial3d(mat),
        Transform::from_translation(pos).with_scale(start_scale),
        NotShadowCaster,
    ));
}

#[allow(clippy::too_many_arguments)]
fn spawn_structure_debris_wave(
    commands: &mut Commands,
    bank: &StructureDebrisMeshBank,
    debris_mats: &mut Assets<StructureDebrisMaterial>,
    t: f32,
    center: Vec3,
    scale: f32,
    team_color: Vec4,
    count: usize,
    high_arc: bool,
    rng_seed: &mut u32,
) {
    if bank.debris_variants.is_empty() {
        return;
    }
    let floor_y = center.y + 0.18;
    for i in 0..count {
        let ang = ((i as f32) / (count as f32)) * std::f32::consts::TAU
            + (next_vfx_rand(rng_seed) - 0.5) * 0.55;
        let radial_r = (0.35 + next_vfx_rand(rng_seed) * 1.45) * scale;
        let spawn_h = (if high_arc { 1.6 } else { 0.45 } + next_vfx_rand(rng_seed) * 2.8) * scale;
        let spawn_pos = center + Vec3::new(ang.cos() * radial_r, spawn_h, ang.sin() * radial_r);

        let out_speed = (if high_arc { 6.5 } else { 5.0 } + next_vfx_rand(rng_seed) * 9.5) * scale.sqrt();
        let up_speed = (if high_arc { 9.5 } else { 5.2 } + next_vfx_rand(rng_seed) * 7.8) * scale.sqrt();
        let vel = Vec3::new(ang.cos() * out_speed, up_speed, ang.sin() * out_speed);

        let ang_vel = Vec3::new(
            (next_vfx_rand(rng_seed) - 0.5) * 11.0,
            (next_vfx_rand(rng_seed) - 0.5) * 11.0,
            (next_vfx_rand(rng_seed) - 0.5) * 11.0,
        );

        let chunk_s = (0.58 + next_vfx_rand(rng_seed) * 0.85) * scale;
        let base_scale = Vec3::new(
            chunk_s * (0.85 + next_vfx_rand(rng_seed) * 0.35),
            chunk_s * (0.85 + next_vfx_rand(rng_seed) * 0.35),
            chunk_s * (0.85 + next_vfx_rand(rng_seed) * 0.35),
        );
        let duration = 6.5 + next_vfx_rand(rng_seed) * 3.5;
        let seed_f = next_vfx_rand(rng_seed) * 97.0;
        let variant_idx = (next_vfx_rand(rng_seed) * bank.debris_variants.len() as f32) as usize
            % bank.debris_variants.len();

        let mat = debris_mats.add(StructureDebrisMaterial {
            uniforms: StructureDestructionUniforms {
                params: Vec4::new(t, 3.0, 0.0, seed_f),
                core_color: Vec4::new(1.0, 0.92, 0.55, 1.0),
                fire_color: Vec4::new(1.0, 0.34, 0.05, 1.0),
                team_color,
            },
        });

        commands.spawn((
            StructureDebrisChunkVfx {
                elapsed: 0.0,
                duration,
                velocity: vel,
                angular_vel: ang_vel,
                floor_y,
                base_scale,
                smoke_trail_cooldown: 0.08 + next_vfx_rand(rng_seed) * 0.14,
                bounces: 0,
                mat_handle: mat.clone(),
            },
            Mesh3d(bank.debris_variants[variant_idx].clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(spawn_pos)
                .with_rotation(Quat::from_euler(
                    EulerRot::XYZ,
                    next_vfx_rand(rng_seed) * std::f32::consts::TAU,
                    next_vfx_rand(rng_seed) * std::f32::consts::TAU,
                    next_vfx_rand(rng_seed) * std::f32::consts::TAU,
                ))
                .with_scale(base_scale),
            NotShadowCaster,
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn update_structure_destruction_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut queue: ResMut<StructureDestructionVfxQueue>,
    bank: Res<StructureDebrisMeshBank>,
    mut vfx_mats: ResMut<Assets<StructureDestructionVfxMaterial>>,
    mut debris_mats: ResMut<Assets<StructureDebrisMaterial>>,
    mut seq_q: Query<(Entity, &mut StructureDestructionSequence)>,
    mut blast_q: Query<
        (Entity, &mut Transform, &mut StructureBlastLayerVfx),
        Without<StructureDebrisChunkVfx>,
    >,
    mut debris_q: Query<
        (Entity, &mut Transform, &mut StructureDebrisChunkVfx),
        Without<StructureBlastLayerVfx>,
    >,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let t = time.elapsed_secs();

    // ۱. ثبت درخواست‌های جدید تخریب Turret / Barrack
    for req in queue.0.drain(..) {
        let scale = if req.is_barrack { 1.38 } else { 1.0 };
        let seed_bits: u32 = req.pos.x.to_bits()
            ^ req.pos.z.to_bits().rotate_left(13)
            ^ t.to_bits()
            ^ 0xD357_2017_u32;
        commands.spawn(StructureDestructionSequence {
            pos: req.pos,
            scale,
            is_barrack: req.is_barrack,
            team_color: Vec4::new(
                req.team_color_rgb.0,
                req.team_color_rgb.1,
                req.team_color_rgb.2,
                1.0,
            ),
            elapsed: 0.0,
            stage: 0,
            rng_seed: seed_bits,
        });
    }

    let (Some(sphere_mesh), Some(plane_mesh)) = (&bank.sphere_mesh, &bank.plane_mesh) else {
        return;
    };

    // ۲. اجرای مراحل ۴گانه انفجار سینمایی با تأخیرهای پلکانی
    for (ent, mut seq) in &mut seq_q {
        let prev_stage = seq.stage;
        let s = seq.scale;
        let center = seq.pos;
        let tc = seq.team_color;

        // مرحله ۰ (t = 0.0s): انفجار هسته اصلی + موج شوک فراصوت + گودال سوخته + موج اول قطعات سه‌بعدی + حلقه غبار زمینی
        if seq.stage == 0 {
            seq.stage = 1;

            // نور انفجار اولیه کورکننده
            commands.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.72, 0.28),
                    intensity: 1_250_000.0 * s,
                    range: 26.0 * s,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(center + Vec3::Y * (2.2 * s)),
                OneShotLightFade {
                    timer: Timer::from_seconds(0.85, TimerMode::Once),
                    initial_intensity: 1_250_000.0 * s,
                },
            ));

            // گوی آتش اصلی (هسته انفجار)
            let s0 = next_vfx_rand(&mut seq.rng_seed) * 40.0;
            spawn_structure_blast_layer(
                &mut commands,
                sphere_mesh.clone(),
                &mut vfx_mats,
                t,
                0,
                s0,
                center + Vec3::Y * (1.8 * s),
                Vec3::splat(0.65 * s),
                Vec3::splat(4.6 * s),
                Vec3::Y * (1.1 * s),
                1.6,
                Vec3::new(0.4, 1.2, 0.3),
                1.35,
                tc,
            );

            // موج شوک فراصوت روی زمین
            let s1 = next_vfx_rand(&mut seq.rng_seed) * 40.0;
            spawn_structure_blast_layer(
                &mut commands,
                plane_mesh.clone(),
                &mut vfx_mats,
                t,
                1,
                s1,
                center + Vec3::Y * 0.16,
                Vec3::splat(1.2 * s),
                Vec3::splat(16.5 * s),
                Vec3::ZERO,
                0.0,
                Vec3::new(0.0, 0.45, 0.0),
                0.72,
                tc,
            );

            // گودال سوخته و اخگرهای تپنده ماندگار روی زمین
            let s2 = next_vfx_rand(&mut seq.rng_seed) * 40.0;
            spawn_structure_blast_layer(
                &mut commands,
                plane_mesh.clone(),
                &mut vfx_mats,
                t,
                4,
                s2,
                center + Vec3::Y * 0.06,
                Vec3::splat(5.8 * s),
                Vec3::splat(6.2 * s),
                Vec3::ZERO,
                0.0,
                Vec3::ZERO,
                14.0,
                tc,
            );

            // حلقه غبار و دود چرخان به سمت بیرون در سطح زمین (۶ ابر پیرامونی)
            for k in 0..6 {
                let ang = (k as f32) * (std::f32::consts::TAU / 6.0)
                    + next_vfx_rand(&mut seq.rng_seed) * 0.35;
                let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                let sd = next_vfx_rand(&mut seq.rng_seed) * 80.0;
                spawn_structure_blast_layer(
                    &mut commands,
                    sphere_mesh.clone(),
                    &mut vfx_mats,
                    t,
                    2,
                    sd,
                    center + dir * (1.3 * s) + Vec3::Y * (0.75 * s),
                    Vec3::splat(1.0 * s),
                    Vec3::splat(3.4 * s),
                    dir * (5.2 * s) + Vec3::Y * (1.2 * s),
                    2.1,
                    Vec3::new(0.3, 0.6, -0.3),
                    2.8 + next_vfx_rand(&mut seq.rng_seed) * 0.8,
                    tc,
                );
            }

            // موج اول پرتاب قطعات سه‌بعدی شکسته
            let wave1_cnt = if seq.is_barrack { 22 } else { 16 };
            spawn_structure_debris_wave(
                &mut commands,
                &bank,
                &mut debris_mats,
                t,
                center,
                s,
                tc,
                wave1_cnt,
                false,
                &mut seq.rng_seed,
            );
        }

        // مرحله ۱ (t >= 0.14s): انفجار ثانویه در بخش بالایی سازه + موج دوم قطعات بلندپرواز + ابر دود میانی
        if seq.stage == 1 && seq.elapsed >= 0.14 {
            seq.stage = 2;
            let off_ang = next_vfx_rand(&mut seq.rng_seed) * std::f32::consts::TAU;
            let off = Vec3::new(off_ang.cos() * 1.1 * s, 3.1 * s, off_ang.sin() * 1.1 * s);

            let sf = next_vfx_rand(&mut seq.rng_seed) * 50.0;
            spawn_structure_blast_layer(
                &mut commands,
                sphere_mesh.clone(),
                &mut vfx_mats,
                t,
                0,
                sf,
                center + off,
                Vec3::splat(0.55 * s),
                Vec3::splat(3.6 * s),
                Vec3::Y * (2.2 * s),
                1.5,
                Vec3::new(-0.5, 1.0, 0.4),
                1.25,
                tc,
            );

            // ۳ ابر دود قارچی بالارونده
            for k in 0..3 {
                let a = (k as f32) * (std::f32::consts::TAU / 3.0)
                    + next_vfx_rand(&mut seq.rng_seed) * 0.5;
                let sd = next_vfx_rand(&mut seq.rng_seed) * 90.0;
                spawn_structure_blast_layer(
                    &mut commands,
                    sphere_mesh.clone(),
                    &mut vfx_mats,
                    t,
                    2,
                    sd,
                    center + Vec3::new(a.cos() * 0.9 * s, (1.8 + k as f32 * 0.7) * s, a.sin() * 0.9 * s),
                    Vec3::splat(1.25 * s),
                    Vec3::splat(4.4 * s),
                    Vec3::new(a.cos() * 1.4 * s, (3.4 + k as f32 * 0.6) * s, a.sin() * 1.4 * s),
                    1.15,
                    Vec3::new(0.25, 0.55, 0.25),
                    3.6 + next_vfx_rand(&mut seq.rng_seed) * 0.9,
                    tc,
                );
            }

            let wave2_cnt = if seq.is_barrack { 16 } else { 12 };
            spawn_structure_debris_wave(
                &mut commands,
                &bank,
                &mut debris_mats,
                t,
                center,
                s,
                tc,
                wave2_cnt,
                true,
                &mut seq.rng_seed,
            );
        }

        // مرحله ۲ (t >= 0.32s): انفجار سوم + موج شوک ثانویه + نور اخگر ماندگار
        if seq.stage == 2 && seq.elapsed >= 0.32 {
            seq.stage = 3;
            let off_ang = next_vfx_rand(&mut seq.rng_seed) * std::f32::consts::TAU;
            let off = Vec3::new(off_ang.cos() * 1.35 * s, 1.3 * s, off_ang.sin() * 1.35 * s);

            let sf = next_vfx_rand(&mut seq.rng_seed) * 60.0;
            spawn_structure_blast_layer(
                &mut commands,
                sphere_mesh.clone(),
                &mut vfx_mats,
                t,
                0,
                sf,
                center + off,
                Vec3::splat(0.50 * s),
                Vec3::splat(3.1 * s),
                Vec3::Y * (1.8 * s),
                1.7,
                Vec3::new(0.4, -0.9, 0.2),
                1.10,
                tc,
            );

            let sr = next_vfx_rand(&mut seq.rng_seed) * 60.0;
            spawn_structure_blast_layer(
                &mut commands,
                plane_mesh.clone(),
                &mut vfx_mats,
                t,
                1,
                sr,
                center + Vec3::Y * 0.20,
                Vec3::splat(1.0 * s),
                Vec3::splat(11.5 * s),
                Vec3::ZERO,
                0.0,
                Vec3::new(0.0, -0.55, 0.0),
                0.62,
                tc,
            );

            commands.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.42, 0.10),
                    intensity: 420_000.0 * s,
                    range: 16.0 * s,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(center + Vec3::Y * (1.2 * s)),
                OneShotLightFade {
                    timer: Timer::from_seconds(3.6, TimerMode::Once),
                    initial_intensity: 420_000.0 * s,
                },
            ));
        }

        // مرحله ۳ (t >= 0.55s): ستون نهایی دود غلیظ و آرام بالارونده
        if seq.stage == 3 && seq.elapsed >= 0.55 {
            for k in 0..3 {
                let a = (k as f32) * 2.1 + next_vfx_rand(&mut seq.rng_seed) * 0.5;
                let sd = next_vfx_rand(&mut seq.rng_seed) * 120.0;
                spawn_structure_blast_layer(
                    &mut commands,
                    sphere_mesh.clone(),
                    &mut vfx_mats,
                    t,
                    2,
                    sd,
                    center + Vec3::new(a.cos() * 0.8 * s, (1.4 + k as f32 * 0.9) * s, a.sin() * 0.8 * s),
                    Vec3::splat(1.4 * s),
                    Vec3::splat(5.2 * s),
                    Vec3::new(a.cos() * 0.7 * s, (2.6 + k as f32 * 0.5) * s, a.sin() * 0.7 * s),
                    0.85,
                    Vec3::new(0.15, 0.35, -0.15),
                    4.6 + next_vfx_rand(&mut seq.rng_seed) * 1.1,
                    tc,
                );
            }
            safe_despawn(&mut commands, ent);
            continue;
        }

        if seq.stage == prev_stage || seq.stage < 4 {
            seq.elapsed += dt;
        }
    }

    // ۳. به‌روزرسانی لایه‌های آتش، موج شوک، دود حجمی و گودال سوخته
    for (ent, mut tf, mut layer) in &mut blast_q {
        layer.elapsed += dt;
        let prog = (layer.elapsed / layer.duration.max(0.01)).clamp(0.0, 1.0);
        if prog >= 1.0 {
            safe_despawn(&mut commands, ent);
            continue;
        }
        let ease = 1.0 - (1.0 - prog).powf(if layer.part == 1 { 2.8 } else { 2.2 });
        tf.scale = layer.start_scale.lerp(layer.end_scale, ease);

        let damp = (-layer.drag * dt).exp();
        layer.velocity *= damp;
        tf.translation += layer.velocity * dt;

        if layer.rot_vel != Vec3::ZERO {
            tf.rotation *= Quat::from_euler(
                EulerRot::XYZ,
                layer.rot_vel.x * dt,
                layer.rot_vel.y * dt,
                layer.rot_vel.z * dt,
            );
        }

        if let Some(mut mat) = vfx_mats.get_mut(&layer.mat_handle) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = prog;
        }
    }

    // ۴. فیزیک سه‌بعدی قطعات شکسته مدل (پرتاب، چرخش، برخورد با زمین، رد دود و سرد شدن)
    let mut trail_seed: u32 = t.to_bits() ^ 0xA1B2_C3D4_u32;
    for (ent, mut tf, mut chunk) in &mut debris_q {
        chunk.elapsed += dt;
        let prog = (chunk.elapsed / chunk.duration.max(0.01)).clamp(0.0, 1.0);
        if prog >= 1.0 {
            safe_despawn(&mut commands, ent);
            continue;
        }

        chunk.velocity.y -= 24.0 * dt;
        tf.translation += chunk.velocity * dt;

        if tf.translation.y < chunk.floor_y {
            tf.translation.y = chunk.floor_y;
            if chunk.velocity.y.abs() > 1.35 && chunk.bounces < 3 {
                chunk.velocity.y = chunk.velocity.y.abs() * 0.36;
                chunk.velocity.x *= 0.62;
                chunk.velocity.z *= 0.62;
                chunk.angular_vel *= 0.58;
                chunk.bounces += 1;
            } else {
                chunk.velocity = Vec3::ZERO;
                chunk.angular_vel = Vec3::ZERO;
            }
        }

        if chunk.angular_vel.length_squared() > 0.001 {
            tf.rotation *= Quat::from_euler(
                EulerRot::XYZ,
                chunk.angular_vel.x * dt,
                chunk.angular_vel.y * dt,
                chunk.angular_vel.z * dt,
            );
        }

        // رد دود ریز از قطعات داغ در حال پرواز
        if chunk.bounces == 0 && chunk.velocity.length_squared() > 12.0 && prog < 0.25 {
            chunk.smoke_trail_cooldown -= dt;
            if chunk.smoke_trail_cooldown <= 0.0 {
                chunk.smoke_trail_cooldown = 0.11;
                let sd = next_vfx_rand(&mut trail_seed) * 100.0;
                spawn_structure_blast_layer(
                    &mut commands,
                    sphere_mesh.clone(),
                    &mut vfx_mats,
                    t,
                    2,
                    sd,
                    tf.translation,
                    Vec3::splat(0.28),
                    Vec3::splat(1.15),
                    Vec3::Y * 1.1,
                    1.5,
                    Vec3::ZERO,
                    0.95,
                    Vec4::new(1.0, 0.5, 0.1, 1.0),
                );
            }
        }

        // در ۲۰٪ پایانی عمر، قطعات به نرمی کوچک شده و در خاکستر فرو می‌روند
        let shrink = if prog > 0.80 {
            ((1.0 - prog) / 0.20).clamp(0.0, 1.0)
        } else {
            1.0
        };
        tf.scale = chunk.base_scale * shrink;

        if let Some(mut mat) = debris_mats.get_mut(&chunk.mat_handle) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = prog;
        }
    }
}

fn cleanup_structure_destruction_vfx_on_exit_system(
    mut commands: Commands,
    mut queue: ResMut<StructureDestructionVfxQueue>,
    seq_q: Query<Entity, With<StructureDestructionSequence>>,
    blast_q: Query<Entity, With<StructureBlastLayerVfx>>,
    debris_q: Query<Entity, With<StructureDebrisChunkVfx>>,
) {
    queue.0.clear();
    for ent in &seq_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &blast_q {
        safe_despawn(&mut commands, ent);
    }
    for ent in &debris_q {
        safe_despawn(&mut commands, ent);
    }
}
fn cleanup_snow_and_biome_on_exit_system(
    mut commands: Commands,
    config: Res<moba_shared::GameConfig>,
    mut snow_state: ResMut<SnowAccumulationState>,
    mut snow_inter: ResMut<SnowInteractionRuntimeState>,
    mut terrain_fx: ResMut<TerrainActionFxRuntimeState>,
    mut tree_impacts: ResMut<TreeImpactQueue>,
    mut snow_materials: ResMut<Assets<SnowExtendedMaterial>>,
    mut leaf_materials: ResMut<Assets<AutumnLeafMaterial>>,
    mut biome_walkers: ResMut<BiomeWalkersState>,
    leaf_field_opt: Option<ResMut<AutumnLeavesFieldState>>,
    mut intercept_q: ResMut<GrenadeInterceptVfxQueue>,
    mut trail_q: ResMut<GrenadeFlightTrailQueue>,
    converted_q: Query<(Entity, &SnowConvertedMaterial)>,
    extra_vfx_q: Query<
        Entity,
        Or<(
            With<GrenadeInterceptParticle>,
            With<OverrideHackHeroVfx>,
            With<BlackoutNearsightHeroVfx>,
            With<SnowGroundTrackEntity>,
            With<SnowSprayParticleEntity>,
            With<TerrainActionTrackEntity>,
            With<TerrainActionSprayEntity>,
        )>,
    >,
) {
    snow_state.snow_amount = 0.0;
    snow_state.night_blend = 0.0;
    snow_state.last_pushed_snow = 0.0;
    snow_state.last_pushed_night = 0.0;
    snow_state.converted_map.clear();
    snow_inter.heroes.clear();
    snow_inter.authoritative_tracks.clear();
    snow_inter.players.clear();
    snow_inter.rng_counter = 1;
    terrain_fx.players.clear();
    terrain_fx.rng_counter = 1;
    tree_impacts.0.clear();

    for (ent, conv) in &converted_q {
        commands
            .entity(ent)
            .remove::<(MeshMaterial3d<SnowExtendedMaterial>, SnowConvertedMaterial)>()
            .insert(MeshMaterial3d(conv.original_handle.clone()));
    }

    let clear_uniforms = build_snow_uniforms(&config, 0.0, 0.0);
    for (_, mat) in snow_materials.iter_mut() {
        mat.extension.uniforms = clear_uniforms;
    }
    for (_, mat) in leaf_materials.iter_mut() {
        mat.uniforms.params.w = 0.0;
    }

    biome_walkers.walkers.clear();
    if let Some(mut leaf_field) = leaf_field_opt {
        leaf_field.prev_walker_pos.clear();
    }
    intercept_q.0.clear();
    trail_q.0.clear();

    for ent in &extra_vfx_q {
        safe_despawn(&mut commands, ent);
    }
}


// =============================================================================
// سیستم افکت‌های چندلایه تعامل با برف (رد پا، برف‌روبی اسلاید، فرود/پرش) با شیدر WESL
// =============================================================================

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct SnowGroundTrackUniforms {
    pub rim_color: Vec4,
    pub shadow_color: Vec4,
    pub params: Vec4,
    pub meta: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SnowGroundTrackMaterial {
    #[uniform(0)]
    pub uniforms: SnowGroundTrackUniforms,
}

impl Material for SnowGroundTrackMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_snow_ground_track.wesl".into()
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

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct SnowSprayUniforms {
    pub core_color: Vec4,
    pub shadow_color: Vec4,
    pub params: Vec4,
    pub meta: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SnowSprayMaterial {
    #[uniform(0)]
    pub uniforms: SnowSprayUniforms,
}

impl Material for SnowSprayMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_snow_spray.wesl".into()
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
struct SnowGroundTrackEntity {
    track_id: u64,
    elapsed: f32,
    lifetime: f32,
}

#[derive(Component)]
struct SnowSprayParticleEntity {
    vel: Vec3,
    elapsed: f32,
    lifetime: f32,
    base_size: f32,
    end_scale_mult: f32,
    spin_speed: f32,
    gravity_mult: f32,
    drag_mult: f32,
}

#[derive(Clone, Debug)]
pub struct SnowHeroSnapshot {
    pub slot_index: usize,
    pub pos: Vec3,
    pub facing_dir: Vec3,
    pub hero_scale: f32,
    pub ground_speed_xz: f32,
    pub current_locomotion: String,
    pub traversal_active: bool,
    pub traversal_anim_name: String,
    pub in_water: bool,
}

#[derive(Default, Clone, Debug)]
struct SnowPlayerTracker {
    last_pos: Option<Vec3>,
    step_accum: f32,
    next_foot_sign: f32,
    slide_trench_accum: f32,
    slide_plow_timer: f32,
    was_traversal_active: bool,
    was_jump_impact_traversal: bool,
    last_travel_dir: Vec3,
}

#[derive(Resource)]
pub struct SnowInteractionRuntimeState {
    pub heroes: Vec<SnowHeroSnapshot>,
    pub authoritative_tracks: Vec<moba_shared::SnowTrackSnapshot>,
    players: HashMap<usize, SnowPlayerTracker>,
    quad_mesh: Option<Handle<Mesh>>,
    ground_quad_mesh: Option<Handle<Mesh>>,
    rng_counter: u64,
}

impl Default for SnowInteractionRuntimeState {
    fn default() -> Self {
        Self {
            heroes: Vec::new(),
            authoritative_tracks: Vec::new(),
            players: HashMap::new(),
            quad_mesh: None,
            ground_quad_mesh: None,
            rng_counter: 1,
        }
    }
}

impl SnowInteractionRuntimeState {
    #[inline]
    fn next_rand01(&mut self) -> f32 {
        self.rng_counter = self
            .rng_counter
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bits = ((self.rng_counter >> 33) as u32) & 0x00ff_ffff;
        (bits as f32) / 16777215.0
    }

    #[inline]
    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_rand01()
    }
}

#[inline]
fn snow_is_valid_ground_locomotion(loco: &str) -> bool {
    loco != "swimming"
        && loco != "treading_water"
        && loco != "climbing_up_wall"
        && loco != "climbing_down_wall"
        && loco != "wall_hang"
}

#[inline]
fn snow_is_slide_anim(anim_name: &str) -> bool {
    let lower = anim_name.to_ascii_lowercase();
    lower.contains("slide")
}

#[inline]
fn snow_is_jump_impact_anim(anim_name: &str) -> bool {
    let lower = anim_name.to_ascii_lowercase();
    !lower.contains("slide")
        && !lower.contains("climb")
        && !lower.contains("swing")
        && (lower.contains("jump")
            || lower.contains("vault")
            || lower.contains("roll")
            || lower.contains("dive"))
}

#[allow(clippy::too_many_arguments)]
fn spawn_authoritative_snow_ground_track(
    commands: &mut Commands,
    materials: &mut Assets<SnowGroundTrackMaterial>,
    pool: &mut VfxMaterialPool,
    ground_mesh: &Handle<Mesh>,
    config: &moba_shared::GameConfig,
    snow_amount: f32,
    night_blend: f32,
    st: &moba_shared::SnowTrackSnapshot,
) {
    let s_cfg = &config.weather.snow_accumulation;
    let si = &s_cfg.interaction;
    let rim = Color::srgb(s_cfg.snow_color_rgb.0, s_cfg.snow_color_rgb.1, s_cfg.snow_color_rgb.2).to_linear();
    let shd = Color::srgb(
        s_cfg.snow_shadow_tint_rgb.0,
        s_cfg.snow_shadow_tint_rgb.1,
        s_cfg.snow_shadow_tint_rgb.2,
    )
    .to_linear();

    let prog = (st.age_secs / st.lifetime_secs.max(0.05)).clamp(0.0, 1.0);
    let uniforms = SnowGroundTrackUniforms {
        rim_color: Vec4::new(rim.red, rim.green, rim.blue, 0.92),
        shadow_color: Vec4::new(shd.red, shd.green, shd.blue, snow_amount),
        params: Vec4::new(prog, st.seed * 100.0, st.mode as f32, st.side_sign),
        meta: Vec4::new(0.0, night_blend, s_cfg.sparkle_strength, 0.0),
    };
    let mat = if let Some(reused) = pool.free_snow_track_mats.pop() {
        if let Some(mut m) = materials.get_mut(&reused) {
            m.uniforms = uniforms;
        }
        reused
    } else {
        materials.add(SnowGroundTrackMaterial { uniforms })
    };

    commands.spawn((
        SnowGroundTrackEntity {
            track_id: st.id,
            elapsed: st.age_secs,
            lifetime: st.lifetime_secs,
        },
        Mesh3d(ground_mesh.clone()),
        MeshMaterial3d(mat),
        Transform {
            translation: Vec3::new(st.pos.x, st.pos.y + si.track_y_offset, st.pos.z),
            rotation: Quat::from_rotation_y(st.yaw),
            scale: Vec3::new(st.size_xz.x, 1.0, st.size_xz.y),
        },
        NotShadowCaster,
    ));
}

#[allow(clippy::too_many_arguments)]
fn spawn_snow_spray_particle(
    commands: &mut Commands,
    materials: &mut Assets<SnowSprayMaterial>,
    pool: &mut VfxMaterialPool,
    quad_mesh: &Handle<Mesh>,
    config: &moba_shared::GameConfig,
    night_blend: f32,
    pos: Vec3,
    vel: Vec3,
    base_size: f32,
    end_scale_mult: f32,
    lifetime: f32,
    mode: f32,
    opacity: f32,
    gravity_mult: f32,
    drag_mult: f32,
    spin_speed: f32,
    seed: f32,
    active_particles: &mut usize,
) {
    let si = &config.weather.snow_accumulation.interaction;
    if *active_particles >= si.max_active_particles {
        return;
    }
    *active_particles += 1;

    let s_cfg = &config.weather.snow_accumulation;
    let core = Color::srgb(s_cfg.snow_color_rgb.0, s_cfg.snow_color_rgb.1, s_cfg.snow_color_rgb.2).to_linear();
    let shd = Color::srgb(
        s_cfg.snow_shadow_tint_rgb.0,
        s_cfg.snow_shadow_tint_rgb.1,
        s_cfg.snow_shadow_tint_rgb.2,
    )
    .to_linear();

    let uniforms = SnowSprayUniforms {
        core_color: Vec4::new(core.red, core.green, core.blue, opacity),
        shadow_color: Vec4::new(shd.red, shd.green, shd.blue, night_blend),
        params: Vec4::new(0.0, seed, mode, seed * std::f32::consts::TAU),
        meta: Vec4::new(0.0, s_cfg.sparkle_strength, 0.0, 0.0),
    };
    let mat = if let Some(reused) = pool.free_snow_spray_mats.pop() {
        if let Some(mut m) = materials.get_mut(&reused) {
            m.uniforms = uniforms;
        }
        reused
    } else {
        materials.add(SnowSprayMaterial { uniforms })
    };

    commands.spawn((
        SnowSprayParticleEntity {
            vel,
            elapsed: 0.0,
            lifetime,
            base_size,
            end_scale_mult,
            spin_speed,
            gravity_mult,
            drag_mult,
        },
        Mesh3d(quad_mesh.clone()),
        MeshMaterial3d(mat),
        Transform::from_translation(pos).with_scale(Vec3::splat(base_size)),
        NotShadowCaster,
    ));
}

#[allow(clippy::too_many_arguments)]
fn update_snow_interaction_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    snow_state: Res<SnowAccumulationState>,
    mut inter: ResMut<SnowInteractionRuntimeState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut track_mats: ResMut<Assets<SnowGroundTrackMaterial>>,
    mut spray_mats: ResMut<Assets<SnowSprayMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut existing_tracks_q: Query<(Entity, &mut SnowGroundTrackEntity, &MeshMaterial3d<SnowGroundTrackMaterial>)>,
    existing_particles_q: Query<(), With<SnowSprayParticleEntity>>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let s_cfg = &config.weather.snow_accumulation;
    let si = &s_cfg.interaction;
    if !s_cfg.enabled || !si.enabled || snow_state.snow_amount < si.min_snow_amount {
        inter.players.clear();
        for (ent, _, mat_h) in &existing_tracks_q {
            if pool.free_snow_track_mats.len() < 256 {
                pool.free_snow_track_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
        }
        return;
    }

    if inter.quad_mesh.is_none() {
        inter.quad_mesh = Some(meshes.add(Rectangle::new(1.0, 1.0)));
    }
    if inter.ground_quad_mesh.is_none() {
        inter.ground_quad_mesh = Some(meshes.add(Plane3d::default().mesh().size(1.0, 1.0)));
    }
    let quad_mesh = inter.quad_mesh.clone().unwrap();
    let ground_mesh = inter.ground_quad_mesh.clone().unwrap();

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let snow_amount = snow_state.snow_amount;
    let night_blend = snow_state.night_blend;

    // همگام‌سازی کامل ردپاها، شیارهای اسلاید و گودال‌های پرش از اسنپ‌شات مرجع سرور (فیلترشده با مه جنگ)
    let auth_tracks = inter.authoritative_tracks.clone();
    let mut seen_ids: HashMap<u64, (f32, f32)> = HashMap::with_capacity(auth_tracks.len());
    for st in &auth_tracks {
        seen_ids.insert(st.id, (st.age_secs, st.lifetime_secs));
    }
    let mut spawned_ids: HashSet<u64> = HashSet::with_capacity(auth_tracks.len());
    for (ent, mut trk, mat_h) in &mut existing_tracks_q {
        if let Some(&(age, life)) = seen_ids.get(&trk.track_id) {
            trk.elapsed = age;
            trk.lifetime = life;
            spawned_ids.insert(trk.track_id);
        } else {
            if pool.free_snow_track_mats.len() < 256 {
                pool.free_snow_track_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
        }
    }
    for st in &auth_tracks {
        if !spawned_ids.contains(&st.id) {
            spawn_authoritative_snow_ground_track(
                &mut commands,
                &mut track_mats,
                &mut pool,
                &ground_mesh,
                &config,
                snow_amount,
                night_blend,
                st,
            );
        }
    }

    if inter.heroes.is_empty() {
        return;
    }
    let mut active_particles = existing_particles_q.iter().count();

    let heroes_snap = inter.heroes.clone();
    for p in &heroes_snap {
        let feet_pos = p.pos;
        let on_water = p.in_water
            || moba_shared::sample_water_surface_at(&config, feet_pos).is_some()
            || feet_pos.y < config.map.canyon.water_y + s_cfg.water_exclusion_margin * 0.25;
        let valid_loco = snow_is_valid_ground_locomotion(&p.current_locomotion);
        let scale = p.hero_scale.max(0.5);

        let mut tracker = inter.players.remove(&p.slot_index).unwrap_or_else(|| SnowPlayerTracker {
            next_foot_sign: 1.0,
            ..default()
        });

        let prev_pos = tracker.last_pos.unwrap_or(feet_pos);
        let delta_xz = Vec3::new(feet_pos.x - prev_pos.x, 0.0, feet_pos.z - prev_pos.z);
        let moved_dist = delta_xz.length();
        // Reset on teleport / respawn jump
        if moved_dist > 8.0 {
            tracker.last_pos = Some(feet_pos);
            tracker.step_accum = 0.0;
            tracker.slide_trench_accum = 0.0;
            tracker.was_traversal_active = p.traversal_active;
            tracker.was_jump_impact_traversal = false;
            inter.players.insert(p.slot_index, tracker);
            continue;
        }

        let move_dir = if moved_dist > 0.002 {
            delta_xz / moved_dist
        } else if tracker.last_travel_dir.length_squared() > 0.001 && p.traversal_active {
            tracker.last_travel_dir
        } else {
            Vec3::new(p.facing_dir.x, 0.0, p.facing_dir.z).normalize_or_zero()
        };
        let right_dir = Vec3::new(move_dir.z, 0.0, -move_dir.x).normalize_or_zero();

        let is_trav = p.traversal_active;
        let is_sliding = is_trav && snow_is_slide_anim(&p.traversal_anim_name);
        let is_jump_act = is_trav && snow_is_jump_impact_anim(&p.traversal_anim_name);

        // ---------------------------------------------------------------------
        // ۱. شروع اکشن Jump Over / Vault / Roll -> اثر جهش روی برف + پاشش برف عقب
        // ---------------------------------------------------------------------
        if is_jump_act && !tracker.was_traversal_active && !on_water && valid_loco {

            let takeoff_count = (si.jump_landing_spray_count / 2).max(4);
            for i in 0..takeoff_count {
                let layer = i % 3;
                let ang = inter.rand_range(-0.95, 0.95);
                let back = -move_dir;
                let rot_back = Vec3::new(
                    back.x * ang.cos() - back.z * ang.sin(),
                    0.0,
                    back.x * ang.sin() + back.z * ang.cos(),
                );
                let spd = inter.rand_range(si.jump_landing_spray_speed_min * 0.7, si.jump_landing_spray_speed_max * 0.85);
                let up = inter.rand_range(si.slide_plow_up_speed_min * 0.7, si.slide_plow_up_speed_max * 0.95);
                let vel = rot_back * spd + Vec3::Y * up;
                let jitter = Vec3::new(inter.rand_range(-0.35, 0.35), 0.12, inter.rand_range(-0.35, 0.35));
                let life = inter.rand_range(si.spray_lifetime_min_secs, si.spray_lifetime_max_secs);
                let (mode, size, end_mult, op, gm, dm) = match layer {
                    0 => (0.0, inter.rand_range(si.spray_size_max * 0.65, si.spray_size_max * 1.15), 2.1, 0.62, 0.25, 1.4),
                    1 => (1.0, inter.rand_range(si.spray_size_min, si.spray_size_max * 0.55), 0.85, 0.90, 1.0, 0.65),
                    _ => (2.0, inter.rand_range(si.spray_size_min * 0.8, si.spray_size_min * 1.6), 0.55, 0.88, 0.35, 1.2),
                };
                let spin = inter.rand_range(-6.0, 6.0);
                let pseed = inter.next_rand01() * 100.0;
                spawn_snow_spray_particle(
                    &mut commands,
                    &mut spray_mats,
                    &mut pool,
                    &quad_mesh,
                    &config,
                    night_blend,
                    feet_pos + jitter,
                    vel,
                    size,
                    end_mult,
                    life,
                    mode,
                    op,
                    gm,
                    dm,
                    spin,
                    pseed,
                    &mut active_particles,
                );
            }
        }

        // ---------------------------------------------------------------------
        // ۲. پایان اکشن Jump Over / Vault / Roll -> گودال فرود + انفجار شعاعی ۳۶۰ درجه برف
        // ---------------------------------------------------------------------
        if !is_trav
            && tracker.was_traversal_active
            && tracker.was_jump_impact_traversal
            && !on_water
            && valid_loco
        {

            for i in 0..si.jump_landing_spray_count {
                let base_ang = (i as f32 / si.jump_landing_spray_count.max(1) as f32) * std::f32::consts::TAU;
                let ang = base_ang + inter.rand_range(-0.22, 0.22);
                let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
                let spd = inter.rand_range(si.jump_landing_spray_speed_min, si.jump_landing_spray_speed_max);
                let layer = i % 3;
                let (mode, size, end_mult, op, up_mult, gm, dm) = match layer {
                    0 => (0.0, inter.rand_range(si.spray_size_max * 0.75, si.spray_size_max * 1.35), 2.35, 0.68, 0.55, 0.22, 1.5),
                    1 => (1.0, inter.rand_range(si.spray_size_min * 1.1, si.spray_size_max * 0.62), 0.85, 0.94, 1.15, 1.05, 0.55),
                    _ => (2.0, inter.rand_range(si.spray_size_min * 0.9, si.spray_size_min * 1.8), 0.50, 0.92, 0.95, 0.30, 1.1),
                };
                let up = inter.rand_range(si.slide_plow_up_speed_min, si.slide_plow_up_speed_max) * up_mult;
                let vel = radial * spd + Vec3::Y * up;
                let offset = radial * inter.rand_range(0.15, 0.55) + Vec3::Y * 0.14;
                let life = inter.rand_range(si.spray_lifetime_min_secs * 1.1, si.spray_lifetime_max_secs * 1.25);
                let spin = inter.rand_range(-7.5, 7.5);
                let pseed = inter.next_rand01() * 100.0;
                spawn_snow_spray_particle(
                    &mut commands,
                    &mut spray_mats,
                    &mut pool,
                    &quad_mesh,
                    &config,
                    night_blend,
                    feet_pos + offset,
                    vel,
                    size,
                    end_mult,
                    life,
                    mode,
                    op,
                    gm,
                    dm,
                    spin,
                    pseed,
                    &mut active_particles,
                );
            }
        }

        // ---------------------------------------------------------------------
        // ۳. اسلاید کردن روی برف -> شیار برف‌روبی ممتد + پاشش V شکل دوطرفه مثل برف‌روب!
        // ---------------------------------------------------------------------
        if is_sliding && !on_water && valid_loco {

            tracker.slide_plow_timer += dt;
            if tracker.slide_plow_timer >= si.slide_plow_interval_secs {
                tracker.slide_plow_timer = 0.0;
                // پاشش همزمان به سمت چپ و راست (مانند تیغه برف‌روب)
                for side in [-1.0_f32, 1.0_f32] {
                    let side_vec = right_dir * side;
                    for i in 0..si.slide_plow_particles_per_side {
                        let layer = i % 3;
                        let side_spd = inter.rand_range(si.slide_plow_side_speed_min, si.slide_plow_side_speed_max);
                        let fwd_spd = inter.rand_range(0.6, 2.4);
                        let up_spd = inter.rand_range(si.slide_plow_up_speed_min, si.slide_plow_up_speed_max);
                        let (mode, size, end_mult, op, up_m, gm, dm) = match layer {
                            0 => (0.0, inter.rand_range(si.spray_size_max * 0.72, si.spray_size_max * 1.28), 2.30, 0.64, 0.65, 0.24, 1.45),
                            1 => (1.0, inter.rand_range(si.spray_size_min * 1.15, si.spray_size_max * 0.60), 0.88, 0.94, 1.15, 1.05, 0.55),
                            _ => (2.0, inter.rand_range(si.spray_size_min * 0.85, si.spray_size_min * 1.65), 0.55, 0.90, 1.05, 0.30, 1.15),
                        };
                        let vel = side_vec * side_spd + move_dir * fwd_spd + Vec3::Y * (up_spd * up_m);
                        let spawn_off = side_vec * inter.rand_range(0.28, 0.62)
                            + move_dir * inter.rand_range(-0.35, 0.45)
                            + Vec3::Y * inter.rand_range(0.08, 0.24);
                        let life = inter.rand_range(si.spray_lifetime_min_secs, si.spray_lifetime_max_secs * 1.15);
                        let spin = inter.rand_range(-8.0, 8.0) * side;
                        let pseed = inter.next_rand01() * 100.0;
                        spawn_snow_spray_particle(
                            &mut commands,
                            &mut spray_mats,
                            &mut pool,
                            &quad_mesh,
                            &config,
                            night_blend,
                            feet_pos + spawn_off,
                            vel,
                            size,
                            end_mult,
                            life,
                            mode,
                            op,
                            gm,
                            dm,
                            spin,
                            pseed,
                            &mut active_particles,
                        );
                    }
                }
            }
        } else {
            tracker.slide_plow_timer = 0.0;
        }

        // ---------------------------------------------------------------------
        // ۴. راه رفتن / دویدن روی برف -> رد پای چپ و راست + پاشش چندلایه برف پشت پاشنه
        // ---------------------------------------------------------------------
        if !is_trav && !on_water && valid_loco && moved_dist > 0.002 {
            tracker.step_accum += moved_dist;
            let step_dist = (si.footprint_step_distance * scale).max(0.25);
            if tracker.step_accum >= step_dist {
                tracker.step_accum -= step_dist;
                let foot_sign = if tracker.next_foot_sign < 0.0 { -1.0 } else { 1.0 };
                tracker.next_foot_sign = -foot_sign;

                let foot_pos = feet_pos + right_dir * (si.footprint_lateral_offset * scale * foot_sign);

                // پاشش چندلایه ذرات برف از پشت پاشنه متناسب با سرعت حرکت
                let speed_xz = p.ground_speed_xz.max(moved_dist / dt.max(0.001));
                let speed_factor = (speed_xz / 5.5).clamp(0.45, 1.45);
                for i in 0..si.footprint_spray_count {
                    let layer = i % 3;
                    let spread = inter.rand_range(-0.75, 0.75);
                    let back = -move_dir;
                    let dir_out = Vec3::new(
                        back.x * spread.cos() - back.z * spread.sin(),
                        0.0,
                        back.x * spread.sin() + back.z * spread.cos(),
                    );
                    let (mode, size, end_mult, op, spd_m, up_m, gm, dm) = match layer {
                        0 => (0.0, inter.rand_range(si.spray_size_max * 0.45, si.spray_size_max * 0.80), 1.95, 0.50, 0.55, 0.48, 0.22, 1.6),
                        1 => (1.0, inter.rand_range(si.spray_size_min * 0.85, si.spray_size_max * 0.38), 0.85, 0.86, 0.95, 0.90, 1.0, 0.70),
                        _ => (2.0, inter.rand_range(si.spray_size_min * 0.70, si.spray_size_min * 1.35), 0.55, 0.80, 0.70, 0.85, 0.30, 1.25),
                    };
                    let spd = inter.rand_range(0.9, 2.5) * speed_factor * spd_m;
                    let up = inter.rand_range(0.8, 2.2) * speed_factor * up_m;
                    let vel = dir_out * spd + right_dir * (foot_sign * inter.rand_range(0.2, 0.8)) + Vec3::Y * up;
                    let life = inter.rand_range(si.spray_lifetime_min_secs * 0.75, si.spray_lifetime_max_secs * 0.85);
                    let spin = inter.rand_range(-5.5, 5.5);
                    let pseed = inter.next_rand01() * 100.0;
                    spawn_snow_spray_particle(
                        &mut commands,
                        &mut spray_mats,
                        &mut pool,
                        &quad_mesh,
                        &config,
                        night_blend,
                        foot_pos + Vec3::Y * 0.08,
                        vel,
                        size,
                        end_mult,
                        life,
                        mode,
                        op,
                        gm,
                        dm,
                        spin,
                        pseed,
                        &mut active_particles,
                    );
                }
            }
        }

        tracker.last_pos = Some(feet_pos);
        tracker.was_traversal_active = is_trav;
        tracker.was_jump_impact_traversal = is_jump_act;
        tracker.last_travel_dir = move_dir;
        inter.players.insert(p.slot_index, tracker);
    }
}

#[allow(clippy::too_many_arguments)]
fn animate_snow_interaction_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    snow_state: Res<SnowAccumulationState>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    mut track_mats: ResMut<Assets<SnowGroundTrackMaterial>>,
    mut spray_mats: ResMut<Assets<SnowSprayMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut tracks_q: Query<(Entity, &mut SnowGroundTrackEntity, &MeshMaterial3d<SnowGroundTrackMaterial>)>,
    mut particles_q: Query<(
        Entity,
        &mut SnowSprayParticleEntity,
        &mut Transform,
        &MeshMaterial3d<SnowSprayMaterial>,
    )>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let elapsed_secs = time.elapsed_secs();
    let si = &config.weather.snow_accumulation.interaction;
    let snow_amount = snow_state.snow_amount;
    let night_blend = snow_state.night_blend;
    let cam_rot = camera_q
        .iter()
        .next()
        .map(|gt| gt.to_scale_rotation_translation().1)
        .unwrap_or(Quat::IDENTITY);

    for (ent, mut trk, mat_h) in &mut tracks_q {
        trk.elapsed += dt;
        if trk.elapsed >= trk.lifetime || snow_amount < 0.02 {
            if pool.free_snow_track_mats.len() < 256 {
                pool.free_snow_track_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
            continue;
        }
        let prog = (trk.elapsed / trk.lifetime.max(0.05)).clamp(0.0, 1.0);
        if let Some(mut mat) = track_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = prog;
            mat.uniforms.shadow_color.w = snow_amount;
            mat.uniforms.meta.x = elapsed_secs;
            mat.uniforms.meta.y = night_blend;
        }
    }

    for (ent, mut pt, mut tf, mat_h) in &mut particles_q {
        pt.elapsed += dt;
        if pt.elapsed >= pt.lifetime {
            if pool.free_snow_spray_mats.len() < 256 {
                pool.free_snow_spray_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
            continue;
        }
        let prog = (pt.elapsed / pt.lifetime.max(0.05)).clamp(0.0, 1.0);
        let drag = (1.0 - si.spray_drag * pt.drag_mult * dt).clamp(0.0, 1.0);
        pt.vel.x *= drag;
        pt.vel.z *= drag;
        pt.vel.y -= si.spray_gravity * pt.gravity_mult * dt;
        tf.translation += pt.vel * dt;
        tf.rotation = cam_rot;

        let cur_scale = pt.base_size * (1.0 + (pt.end_scale_mult - 1.0) * prog);
        tf.scale = Vec3::splat(cur_scale.max(0.01));

        if let Some(mut mat) = spray_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = prog;
            mat.uniforms.params.w += pt.spin_speed * dt;
            mat.uniforms.shadow_color.w = night_blend;
            mat.uniforms.meta.x = elapsed_secs;
        }
    }
}
// =============================================================================
//  MULTI-LAYER WESL SLIDE & JUMP-OVER VFX FOR CLEAR (DRY DUST) & RAINY (WET MUD/SPLASH)
// =============================================================================

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct TerrainActionTrackUniforms {
    pub primary_color: Vec4,
    pub secondary_color: Vec4,
    pub params: Vec4,
    pub fx_data: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainActionTrackMaterial {
    #[uniform(0)]
    pub uniforms: TerrainActionTrackUniforms,
}

impl Material for TerrainActionTrackMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_terrain_action_track.wesl".into()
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

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct TerrainActionSprayUniforms {
    pub core_color: Vec4,
    pub shadow_color: Vec4,
    pub params: Vec4,
    pub fx_data: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainActionSprayMaterial {
    #[uniform(0)]
    pub uniforms: TerrainActionSprayUniforms,
}

impl Material for TerrainActionSprayMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/vfx_terrain_action_spray.wesl".into()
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
struct TerrainActionTrackEntity {
    elapsed: f32,
    lifetime: f32,
}

#[derive(Component)]
struct TerrainActionSprayEntity {
    vel: Vec3,
    elapsed: f32,
    lifetime: f32,
    base_size: f32,
    end_scale_mult: f32,
    spin_speed: f32,
    gravity_mult: f32,
    drag_mult: f32,
}

#[derive(Default, Clone, Debug)]
struct TerrainActionPlayerTracker {
    last_pos: Option<Vec3>,
    slide_spray_timer: f32,
    was_traversal_active: bool,
    was_jump_impact_traversal: bool,
    last_travel_dir: Vec3,
}

#[derive(Resource)]
pub struct TerrainActionFxRuntimeState {
    players: HashMap<usize, TerrainActionPlayerTracker>,
    quad_mesh: Option<Handle<Mesh>>,
    ground_quad_mesh: Option<Handle<Mesh>>,
    rng_counter: u64,
}

impl Default for TerrainActionFxRuntimeState {
    fn default() -> Self {
        Self {
            players: HashMap::new(),
            quad_mesh: None,
            ground_quad_mesh: None,
            rng_counter: 1,
        }
    }
}

impl TerrainActionFxRuntimeState {
    #[inline]
    fn next_rand01(&mut self) -> f32 {
        self.rng_counter = self
            .rng_counter
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bits = ((self.rng_counter >> 33) as u32) & 0x00ff_ffff;
        (bits as f32) / 16777215.0
    }

    #[inline]
    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_rand01()
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_terrain_action_track(
    commands: &mut Commands,
    materials: &mut Assets<TerrainActionTrackMaterial>,
    pool: &mut VfxMaterialPool,
    ground_mesh: &Handle<Mesh>,
    config: &moba_shared::GameConfig,
    is_rainy: bool,
    night_blend: f32,
    pos: Vec3,
    forward_xz: Vec3,
    size_xz: Vec2,
    lifetime: f32,
    mode: f32,
    seed: f32,
    active_tracks: &mut usize,
) {
    let ta = &config.weather.terrain_action_fx;
    if *active_tracks >= ta.max_active_tracks {
        return;
    }
    *active_tracks += 1;

    let (prim_rgb, sec_rgb) = if is_rainy {
        (ta.rain_splash_color_rgb, ta.rain_mud_color_rgb)
    } else {
        (ta.dry_dust_color_rgb, ta.dry_earth_color_rgb)
    };
    let prim = Color::srgb(prim_rgb.0, prim_rgb.1, prim_rgb.2).to_linear();
    let sec = Color::srgb(sec_rgb.0, sec_rgb.1, sec_rgb.2).to_linear();

    let dir = Vec3::new(forward_xz.x, 0.0, forward_xz.z).normalize_or_zero();
    let yaw = if dir.length_squared() > 0.0001 {
        dir.x.atan2(dir.z)
    } else {
        0.0
    };

    let uniforms = TerrainActionTrackUniforms {
        primary_color: Vec4::new(prim.red, prim.green, prim.blue, 0.90),
        secondary_color: Vec4::new(sec.red, sec.green, sec.blue, 1.0),
        params: Vec4::new(0.0, seed, mode, if is_rainy { 1.0 } else { 0.0 }),
        fx_data: Vec4::new(0.0, night_blend, 0.0, 0.0),
    };
    let mat = if let Some(reused) = pool.free_terrain_track_mats.pop() {
        if let Some(mut m) = materials.get_mut(&reused) {
            m.uniforms = uniforms;
        }
        reused
    } else {
        materials.add(TerrainActionTrackMaterial { uniforms })
    };

    commands.spawn((
        TerrainActionTrackEntity {
            elapsed: 0.0,
            lifetime,
        },
        Mesh3d(ground_mesh.clone()),
        MeshMaterial3d(mat),
        Transform {
            translation: Vec3::new(pos.x, pos.y + ta.track_y_offset, pos.z),
            rotation: Quat::from_rotation_y(yaw),
            scale: Vec3::new(size_xz.x, 1.0, size_xz.y),
        },
        NotShadowCaster,
    ));
}

#[allow(clippy::too_many_arguments)]
fn spawn_terrain_action_spray(
    commands: &mut Commands,
    materials: &mut Assets<TerrainActionSprayMaterial>,
    pool: &mut VfxMaterialPool,
    quad_mesh: &Handle<Mesh>,
    config: &moba_shared::GameConfig,
    is_rainy: bool,
    night_blend: f32,
    pos: Vec3,
    vel: Vec3,
    base_size: f32,
    end_scale_mult: f32,
    lifetime: f32,
    mode: f32,
    opacity: f32,
    gravity_mult: f32,
    drag_mult: f32,
    spin_speed: f32,
    seed: f32,
    active_particles: &mut usize,
) {
    let ta = &config.weather.terrain_action_fx;
    if *active_particles >= ta.max_active_particles {
        return;
    }
    *active_particles += 1;

    let (core_rgb, shd_rgb) = if is_rainy {
        (ta.rain_splash_color_rgb, ta.rain_mud_color_rgb)
    } else {
        (ta.dry_dust_color_rgb, ta.dry_earth_color_rgb)
    };
    let core = Color::srgb(core_rgb.0, core_rgb.1, core_rgb.2).to_linear();
    let shd = Color::srgb(shd_rgb.0, shd_rgb.1, shd_rgb.2).to_linear();

    let uniforms = TerrainActionSprayUniforms {
        core_color: Vec4::new(core.red, core.green, core.blue, opacity),
        shadow_color: Vec4::new(shd.red, shd.green, shd.blue, 1.0),
        params: Vec4::new(0.0, seed, mode, seed * std::f32::consts::TAU),
        fx_data: Vec4::new(0.0, night_blend, 0.0, 0.0),
    };
    let mat = if let Some(reused) = pool.free_terrain_spray_mats.pop() {
        if let Some(mut m) = materials.get_mut(&reused) {
            m.uniforms = uniforms;
        }
        reused
    } else {
        materials.add(TerrainActionSprayMaterial { uniforms })
    };

    commands.spawn((
        TerrainActionSprayEntity {
            vel,
            elapsed: 0.0,
            lifetime,
            base_size,
            end_scale_mult,
            spin_speed,
            gravity_mult,
            drag_mult,
        },
        Mesh3d(quad_mesh.clone()),
        MeshMaterial3d(mat),
        Transform::from_translation(pos).with_scale(Vec3::splat(base_size)),
        NotShadowCaster,
    ));
}

#[allow(clippy::too_many_arguments)]
fn update_terrain_action_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    weather_vfx: Res<WeatherVfxState>,
    snow_state: Res<SnowAccumulationState>,
    snow_inter: Res<SnowInteractionRuntimeState>,
    mut fx: ResMut<TerrainActionFxRuntimeState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut track_mats: ResMut<Assets<TerrainActionTrackMaterial>>,
    mut spray_mats: ResMut<Assets<TerrainActionSprayMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    existing_tracks_q: Query<(), With<TerrainActionTrackEntity>>,
    existing_particles_q: Query<(), With<TerrainActionSprayEntity>>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let s_cfg = &config.weather.snow_accumulation;
    let si = &s_cfg.interaction;
    let ta = &config.weather.terrain_action_fx;
    let snow_is_active = s_cfg.enabled && si.enabled && snow_state.snow_amount >= si.min_snow_amount;
    // فقط در هوای صاف و بارانی اجرا شود (در هوای برفی سیستم برف مسئول است)
    if !ta.enabled || snow_is_active {
        fx.players.clear();
        return;
    }

    if snow_inter.heroes.is_empty() {
        return;
    }

    if fx.quad_mesh.is_none() {
        fx.quad_mesh = Some(meshes.add(Rectangle::new(1.0, 1.0)));
    }
    if fx.ground_quad_mesh.is_none() {
        fx.ground_quad_mesh = Some(meshes.add(Plane3d::default().mesh().size(1.0, 1.0)));
    }
    let quad_mesh = fx.quad_mesh.clone().unwrap();
    let ground_mesh = fx.ground_quad_mesh.clone().unwrap();

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let is_rainy = weather_vfx.active_weather == Some(moba_shared::WeatherKind::Rainy);
    let night_blend = snow_state.night_blend;
    let mut active_tracks = existing_tracks_q.iter().count();
    let mut active_particles = existing_particles_q.iter().count();

    let mode_offset = if is_rainy { 3.0_f32 } else { 0.0_f32 };
    let jump_track_mode = if is_rainy { 3.0_f32 } else { 1.0_f32 };

    for p in &snow_inter.heroes {
        let feet_pos = p.pos;
        let on_water = p.in_water
            || moba_shared::sample_water_surface_at(&config, feet_pos).is_some()
            || feet_pos.y < config.map.canyon.water_y + s_cfg.water_exclusion_margin * 0.25;
        let valid_loco = snow_is_valid_ground_locomotion(&p.current_locomotion);
        let scale = p.hero_scale.max(0.5);

        let mut tracker = fx.players.remove(&p.slot_index).unwrap_or_default();
        let prev_pos = tracker.last_pos.unwrap_or(feet_pos);
        let delta_xz = Vec3::new(feet_pos.x - prev_pos.x, 0.0, feet_pos.z - prev_pos.z);
        let moved_dist = delta_xz.length();
        if moved_dist > 8.0 {
            tracker.last_pos = Some(feet_pos);
            tracker.slide_spray_timer = 0.0;
            tracker.was_traversal_active = p.traversal_active;
            tracker.was_jump_impact_traversal = false;
            fx.players.insert(p.slot_index, tracker);
            continue;
        }

        let move_dir = if moved_dist > 0.002 {
            delta_xz / moved_dist
        } else if tracker.last_travel_dir.length_squared() > 0.001 && p.traversal_active {
            tracker.last_travel_dir
        } else {
            Vec3::new(p.facing_dir.x, 0.0, p.facing_dir.z).normalize_or_zero()
        };
        let right_dir = Vec3::new(move_dir.z, 0.0, -move_dir.x).normalize_or_zero();

        let is_trav = p.traversal_active;
        let is_sliding = is_trav && snow_is_slide_anim(&p.traversal_anim_name);
        let is_jump_act = is_trav && snow_is_jump_impact_anim(&p.traversal_anim_name);

        // ۱. تیک‌آف Jump Over / Vault / Roll در هوای صاف (گردوخاک و سنگریزه) یا بارانی (پاشش آب و گل)
        if is_jump_act && !tracker.was_traversal_active && !on_water && valid_loco {
            let r = ta.jump_takeoff_scuff_radius * scale;
            let seed = fx.next_rand01() * 100.0;
            spawn_terrain_action_track(
                &mut commands,
                &mut track_mats,
                &mut pool,
                &ground_mesh,
                &config,
                is_rainy,
                night_blend,
                feet_pos,
                move_dir,
                Vec2::splat(r * 1.5),
                ta.jump_scuff_lifetime_secs,
                jump_track_mode,
                seed,
                &mut active_tracks,
            );

            let takeoff_count = (ta.jump_landing_spray_count / 2).max(5);
            for i in 0..takeoff_count {
                let layer = i % 3;
                let ang = fx.rand_range(-0.95, 0.95);
                let back = -move_dir;
                let rot_back = Vec3::new(
                    back.x * ang.cos() - back.z * ang.sin(),
                    0.0,
                    back.x * ang.sin() + back.z * ang.cos(),
                );
                let spd = fx.rand_range(ta.jump_landing_spray_speed_min * 0.65, ta.jump_landing_spray_speed_max * 0.85);
                let up = fx.rand_range(ta.slide_spray_up_speed_min * 0.75, ta.slide_spray_up_speed_max * 0.95);
                let vel = rot_back * spd + Vec3::Y * up;
                let jitter = Vec3::new(fx.rand_range(-0.35, 0.35), 0.12, fx.rand_range(-0.35, 0.35));
                let life = fx.rand_range(ta.spray_lifetime_min_secs, ta.spray_lifetime_max_secs);
                let (mode, size, end_mult, op, gm, dm) = match layer {
                    0 => (mode_offset + 0.0, fx.rand_range(ta.spray_size_max * 0.65, ta.spray_size_max * 1.15), 2.25, 0.66, 0.20, 1.45),
                    1 => (mode_offset + 1.0, fx.rand_range(ta.spray_size_min, ta.spray_size_max * 0.52), 0.85, 0.92, 1.05, 0.60),
                    _ => (mode_offset + 2.0, fx.rand_range(ta.spray_size_min * 0.8, ta.spray_size_min * 1.5), 0.55, 0.88, 0.35, 1.15),
                };
                let spin = fx.rand_range(-6.5, 6.5);
                let pseed = fx.next_rand01() * 100.0;
                spawn_terrain_action_spray(
                    &mut commands,
                    &mut spray_mats,
                    &mut pool,
                    &quad_mesh,
                    &config,
                    is_rainy,
                    night_blend,
                    feet_pos + jitter,
                    vel,
                    size,
                    end_mult,
                    life,
                    mode,
                    op,
                    gm,
                    dm,
                    spin,
                    pseed,
                    &mut active_particles,
                );
            }
        }

        // ۲. فرود Jump Over / Vault / Roll -> موج ضربه ۳۶۰ درجه گردوخاک یا حلقه‌های پاشش باران
        if !is_trav
            && tracker.was_traversal_active
            && tracker.was_jump_impact_traversal
            && !on_water
            && valid_loco
        {
            let r = ta.jump_landing_scuff_radius * scale;
            let seed = fx.next_rand01() * 100.0;
            spawn_terrain_action_track(
                &mut commands,
                &mut track_mats,
                &mut pool,
                &ground_mesh,
                &config,
                is_rainy,
                night_blend,
                feet_pos,
                move_dir,
                Vec2::splat(r * 1.75),
                ta.jump_scuff_lifetime_secs,
                jump_track_mode,
                seed,
                &mut active_tracks,
            );

            for i in 0..ta.jump_landing_spray_count {
                let base_ang = (i as f32 / ta.jump_landing_spray_count.max(1) as f32) * std::f32::consts::TAU;
                let ang = base_ang + fx.rand_range(-0.22, 0.22);
                let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
                let spd = fx.rand_range(ta.jump_landing_spray_speed_min, ta.jump_landing_spray_speed_max);
                let layer = i % 3;
                let (mode, size, end_mult, op, up_mult, gm, dm) = match layer {
                    0 => (mode_offset + 0.0, fx.rand_range(ta.spray_size_max * 0.78, ta.spray_size_max * 1.40), 2.45, 0.70, 0.55, 0.18, 1.55),
                    1 => (mode_offset + 1.0, fx.rand_range(ta.spray_size_min * 1.1, ta.spray_size_max * 0.58), 0.88, 0.94, 1.15, 1.08, 0.52),
                    _ => (mode_offset + 2.0, fx.rand_range(ta.spray_size_min * 0.9, ta.spray_size_min * 1.7), 0.52, 0.90, 0.95, 0.30, 1.10),
                };
                let up = fx.rand_range(ta.slide_spray_up_speed_min, ta.slide_spray_up_speed_max) * up_mult;
                let vel = radial * spd + Vec3::Y * up;
                let offset = radial * fx.rand_range(0.15, 0.55) + Vec3::Y * 0.14;
                let life = fx.rand_range(ta.spray_lifetime_min_secs * 1.1, ta.spray_lifetime_max_secs * 1.25);
                let spin = fx.rand_range(-7.5, 7.5);
                let pseed = fx.next_rand01() * 100.0;
                spawn_terrain_action_spray(
                    &mut commands,
                    &mut spray_mats,
                    &mut pool,
                    &quad_mesh,
                    &config,
                    is_rainy,
                    night_blend,
                    feet_pos + offset,
                    vel,
                    size,
                    end_mult,
                    life,
                    mode,
                    op,
                    gm,
                    dm,
                    spin,
                    pseed,
                    &mut active_particles,
                );
            }
        }

        // ۳. اسلاید در هوای صاف و بارانی: فقط پخش ذرات به اطراف (خط زمین فقط در هوای برفی نمایش داده می‌شود)
        if is_sliding && !on_water && valid_loco {
            tracker.slide_spray_timer += dt;
            if tracker.slide_spray_timer >= ta.slide_spray_interval_secs {
                tracker.slide_spray_timer = 0.0;
                for side in [-1.0_f32, 1.0_f32] {
                    let side_vec = right_dir * side;
                    for i in 0..ta.slide_spray_particles_per_side {
                        let layer = i % 3;
                        let side_spd = fx.rand_range(ta.slide_spray_side_speed_min, ta.slide_spray_side_speed_max);
                        let fwd_spd = fx.rand_range(0.5, 2.2);
                        let up_spd = fx.rand_range(ta.slide_spray_up_speed_min, ta.slide_spray_up_speed_max);
                        let (mode, size, end_mult, op, up_m, gm, dm) = match layer {
                            0 => (mode_offset + 0.0, fx.rand_range(ta.spray_size_max * 0.72, ta.spray_size_max * 1.32), 2.35, 0.66, 0.65, 0.20, 1.48),
                            1 => (mode_offset + 1.0, fx.rand_range(ta.spray_size_min * 1.15, ta.spray_size_max * 0.56), 0.88, 0.94, 1.15, 1.08, 0.52),
                            _ => (mode_offset + 2.0, fx.rand_range(ta.spray_size_min * 0.85, ta.spray_size_min * 1.65), 0.55, 0.90, 1.05, 0.30, 1.15),
                        };
                        let vel = side_vec * side_spd + move_dir * fwd_spd + Vec3::Y * (up_spd * up_m);
                        let spawn_off = side_vec * fx.rand_range(0.28, 0.62)
                            + move_dir * fx.rand_range(-0.35, 0.45)
                            + Vec3::Y * fx.rand_range(0.08, 0.24);
                        let life = fx.rand_range(ta.spray_lifetime_min_secs, ta.spray_lifetime_max_secs * 1.15);
                        let spin = fx.rand_range(-8.0, 8.0) * side;
                        let pseed = fx.next_rand01() * 100.0;
                        spawn_terrain_action_spray(
                            &mut commands,
                            &mut spray_mats,
                            &mut pool,
                            &quad_mesh,
                            &config,
                            is_rainy,
                            night_blend,
                            feet_pos + spawn_off,
                            vel,
                            size,
                            end_mult,
                            life,
                            mode,
                            op,
                            gm,
                            dm,
                            spin,
                            pseed,
                            &mut active_particles,
                        );
                    }
                }
            }
        } else {
            tracker.slide_spray_timer = 0.0;
        }

        tracker.last_pos = Some(feet_pos);
        tracker.was_traversal_active = is_trav;
        tracker.was_jump_impact_traversal = is_jump_act;
        tracker.last_travel_dir = move_dir;
        fx.players.insert(p.slot_index, tracker);
    }
}

#[allow(clippy::too_many_arguments)]
fn animate_terrain_action_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    snow_state: Res<SnowAccumulationState>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    mut track_mats: ResMut<Assets<TerrainActionTrackMaterial>>,
    mut spray_mats: ResMut<Assets<TerrainActionSprayMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    mut tracks_q: Query<(Entity, &mut TerrainActionTrackEntity, &MeshMaterial3d<TerrainActionTrackMaterial>)>,
    mut particles_q: Query<(
        Entity,
        &mut TerrainActionSprayEntity,
        &mut Transform,
        &MeshMaterial3d<TerrainActionSprayMaterial>,
    )>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let elapsed_secs = time.elapsed_secs();
    let ta = &config.weather.terrain_action_fx;
    let night_blend = snow_state.night_blend;
    let cam_rot = camera_q
        .iter()
        .next()
        .map(|gt| gt.to_scale_rotation_translation().1)
        .unwrap_or(Quat::IDENTITY);

    for (ent, mut trk, mat_h) in &mut tracks_q {
        trk.elapsed += dt;
        if trk.elapsed >= trk.lifetime {
            if pool.free_terrain_track_mats.len() < 128 {
                pool.free_terrain_track_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
            continue;
        }
        let prog = (trk.elapsed / trk.lifetime.max(0.05)).clamp(0.0, 1.0);
        if let Some(mut mat) = track_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = prog;
            mat.uniforms.fx_data.x = elapsed_secs;
            mat.uniforms.fx_data.y = night_blend;
        }
    }

    for (ent, mut pt, mut tf, mat_h) in &mut particles_q {
        pt.elapsed += dt;
        if pt.elapsed >= pt.lifetime {
            if pool.free_terrain_spray_mats.len() < 128 {
                pool.free_terrain_spray_mats.push(mat_h.0.clone());
            }
            safe_despawn(&mut commands, ent);
            continue;
        }
        let prog = (pt.elapsed / pt.lifetime.max(0.05)).clamp(0.0, 1.0);
        let drag = (1.0 - ta.spray_drag * pt.drag_mult * dt).clamp(0.0, 1.0);
        pt.vel.x *= drag;
        pt.vel.z *= drag;
        pt.vel.y -= ta.spray_gravity * pt.gravity_mult * dt;
        tf.translation += pt.vel * dt;
        tf.rotation = cam_rot;

        let cur_scale = pt.base_size * (1.0 + (pt.end_scale_mult - 1.0) * prog);
        tf.scale = Vec3::splat(cur_scale.max(0.01));

        if let Some(mut mat) = spray_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = prog;
            mat.uniforms.params.w += pt.spin_speed * dt;
            mat.uniforms.fx_data.x = elapsed_secs;
            mat.uniforms.fx_data.y = night_blend;
        }
    }
}
// =============================================================================
//  TREE BULLET-IMPACT SHAKE (UPPER 3/4 VERTEX BEND) & WINTER CANOPY SNOW SCATTER
// =============================================================================

#[derive(Clone, Copy, Debug)]
pub struct TreeImpactEvent {
    pub impact_pos: Vec3,
    pub bullet_dir: Vec3,
    pub strength: f32,
}

#[derive(Resource, Default, Debug)]
pub struct TreeImpactQueue(pub Vec<TreeImpactEvent>);

#[derive(Clone, Debug)]
struct TreeShakeMeshClone {
    entity: Entity,
    original_mesh: Handle<Mesh>,
    cloned_mesh: Handle<Mesh>,
    base_positions: Vec<[f32; 3]>,
    bend_weights: Vec<f32>,
    world_to_local_dir: Mat3,
}

#[derive(Component, Clone, Debug)]
pub struct TreeHitShakeVisual {
    #[allow(dead_code)]
    pub base_translation: Vec3,
    pub trunk_radius: f32,
    pub canopy_radius: f32,
    pub trunk_height: f32,
    #[allow(dead_code)]
    pub canopy_height: f32,
    pub amplitude: f32,
    pub elapsed: f32,
    pub hit_dir_world: Vec3,
    pub aftershock_snow_timer: f32,
    pub aftershock_drop_accum: f32,
    /// واقعی‌ترین ارتفاع و شعاع تاج اندازه‌گیری‌شده از ورتکس‌های واقعی مدل GLB در فضای جهان
    pub measured_min_y: Option<f32>,
    pub measured_max_y: Option<f32>,
    pub measured_canopy_radius: Option<f32>,
    active_clones: Vec<TreeShakeMeshClone>,
}

impl TreeHitShakeVisual {
    pub fn new(
        base_translation: Vec3,
        trunk_radius: f32,
        canopy_radius: f32,
        trunk_height: f32,
        canopy_height: f32,
    ) -> Self {
        Self {
            base_translation,
            trunk_radius: trunk_radius.max(0.35),
            canopy_radius: canopy_radius.max(1.2),
            trunk_height: trunk_height.max(1.5),
            canopy_height: canopy_height.max(1.5),
            amplitude: 0.0,
            elapsed: 0.0,
            hit_dir_world: Vec3::Z,
            aftershock_snow_timer: 0.0,
            aftershock_drop_accum: 0.0,
            measured_min_y: None,
            measured_max_y: None,
            measured_canopy_radius: None,
            active_clones: Vec::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_tree_snow_falloff_burst(
    commands: &mut Commands,
    spray_mats: &mut Assets<SnowSprayMaterial>,
    pool: &mut VfxMaterialPool,
    quad_mesh: &Handle<Mesh>,
    config: &moba_shared::GameConfig,
    inter: &mut SnowInteractionRuntimeState,
    night_blend: f32,
    tree_center_xz: Vec2,
    canopy_min_y: f32,
    canopy_max_y: f32,
    canopy_radius: f32,
    impact_pos: Vec3,
    bullet_dir_xz: Vec3,
    impact_count: usize,
    canopy_count: usize,
    active_particles: &mut usize,
) {
    let si = &config.weather.snow_accumulation.interaction;
    let max_cap = si.max_active_particles.saturating_add(110);

    // ۱. پاشش مستقیم برف از نقطه برخورد تیر روی تنه / شاخه
    for i in 0..impact_count {
        if *active_particles >= max_cap {
            break;
        }
        let layer = i % 3;
        let ang = inter.rand_range(0.0, std::f32::consts::TAU);
        let spread = Vec3::new(ang.cos(), 0.0, ang.sin());
        let out_dir = (spread * 0.72 - bullet_dir_xz * 0.45).normalize_or_zero();
        let (mode, size, end_mult, op, spd_m, up_m, gm, dm) = match layer {
            0 => (0.0, inter.rand_range(si.spray_size_max * 0.70, si.spray_size_max * 1.25), 2.15, 0.78, 0.65, 0.55, 0.22, 1.45),
            1 => (1.0, inter.rand_range(si.spray_size_min * 1.2, si.spray_size_max * 0.64), 0.88, 0.96, 1.05, 0.95, 0.92, 0.55),
            _ => (2.0, inter.rand_range(si.spray_size_min * 0.95, si.spray_size_min * 1.75), 0.58, 0.94, 0.85, 0.85, 0.30, 1.10),
        };
        let spd = inter.rand_range(1.4, 3.8) * spd_m;
        let up = inter.rand_range(0.7, 2.3) * up_m;
        let vel = out_dir * spd + Vec3::Y * up;
        let jitter = Vec3::new(
            inter.rand_range(-0.28, 0.28),
            inter.rand_range(-0.20, 0.26),
            inter.rand_range(-0.28, 0.28),
        );
        let life = inter.rand_range(si.spray_lifetime_min_secs * 1.15, si.spray_lifetime_max_secs * 1.45);
        let spin = inter.rand_range(-7.0, 7.0);
        let pseed = inter.next_rand01() * 100.0;
        let mut temp_count = (*active_particles).min(si.max_active_particles.saturating_sub(1));
        spawn_snow_spray_particle(
            commands,
            spray_mats,
            pool,
            quad_mesh,
            config,
            night_blend,
            impact_pos + jitter,
            vel,
            size,
            end_mult,
            life,
            mode,
            op,
            gm,
            dm,
            spin,
            pseed,
            &mut temp_count,
        );
        *active_particles += 1;
    }

    // ۲. ریزش و پخش‌شدن برف دقیقاً از ارتفاع واقعی شاخه‌ها و تاج درخت به اطراف و پایین
    let safe_max_y = canopy_max_y.max(canopy_min_y + 0.5);
    for i in 0..canopy_count {
        if *active_particles >= max_cap {
            break;
        }
        let layer = i % 3;
        let ang = (i as f32 / canopy_count.max(1) as f32) * std::f32::consts::TAU
            + inter.rand_range(-0.35, 0.35);
        let rad_frac = inter.rand_range(0.18, 0.88);
        let radial = Vec3::new(ang.cos(), 0.0, ang.sin());
        let spawn_y = inter.rand_range(canopy_min_y, safe_max_y);
        let spawn_pos = Vec3::new(
            tree_center_xz.x + radial.x * canopy_radius * rad_frac,
            spawn_y,
            tree_center_xz.y + radial.z * canopy_radius * rad_frac,
        );

        let (mode, size, end_mult, op, out_spd, up_spd, gm, dm, life_mult) = match layer {
            // ابر نرم پودر برف که از شاخه‌ها کنده شده و به اطراف پخش می‌شود
            0 => (
                0.0,
                inter.rand_range(si.spray_size_max * 0.90, si.spray_size_max * 1.65),
                2.30,
                0.76,
                inter.rand_range(1.1, 2.9),
                inter.rand_range(-0.6, 0.7),
                0.24,
                1.30,
                1.65,
            ),
            // توده‌های برف سنگین‌تر که از شاخه‌ها روی زمین اطراف درخت می‌ریزند
            1 => (
                1.0,
                inter.rand_range(si.spray_size_min * 1.35, si.spray_size_max * 0.74),
                0.88,
                0.96,
                inter.rand_range(1.3, 3.3),
                inter.rand_range(-0.2, 1.1),
                0.82,
                0.45,
                1.45,
            ),
            // ذرات درخشان کریستال برف معلق در هوا
            _ => (
                2.0,
                inter.rand_range(si.spray_size_min * 1.0, si.spray_size_min * 1.95),
                0.58,
                0.94,
                inter.rand_range(0.9, 2.5),
                inter.rand_range(-0.4, 0.9),
                0.28,
                1.00,
                1.70,
            ),
        };
        let vel = radial * out_spd + bullet_dir_xz * inter.rand_range(0.25, 1.0) + Vec3::Y * up_spd;
        let life = inter.rand_range(si.spray_lifetime_min_secs, si.spray_lifetime_max_secs) * life_mult;
        let spin = inter.rand_range(-6.5, 6.5);
        let pseed = inter.next_rand01() * 100.0;
        let mut temp_count = (*active_particles).min(si.max_active_particles.saturating_sub(1));
        spawn_snow_spray_particle(
            commands,
            spray_mats,
            pool,
            quad_mesh,
            config,
            night_blend,
            spawn_pos,
            vel,
            size,
            end_mult,
            life,
            mode,
            op,
            gm,
            dm,
            spin,
            pseed,
            &mut temp_count,
        );
        *active_particles += 1;
    }
}

/// آماده‌سازی کلون موقت مش‌های درخت برای خم‌شدن واقعی ۳/۴ بالایی (با قفل کامل ۱/۴ پایینی تنه و ریشه)
fn ensure_tree_shake_mesh_clones(
    tree_root_ent: Entity,
    tree_v: &mut TreeHitShakeVisual,
    tree_center_xz: Vec2,
    children_q: &Query<&Children>,
    mesh_q: &mut Query<(&mut Mesh3d, &GlobalTransform)>,
    meshes: &mut Assets<Mesh>,
) {
    if !tree_v.active_clones.is_empty() {
        return;
    }

    // ۱. یافتن تمام مش‌های فرزند این درخت و اندازه‌گیری دقیق کمترین/بیشترین ارتفاع و شعاع تاج در فضای جهان
    let mut mesh_entities: Vec<Entity> = Vec::new();
    if mesh_q.get(tree_root_ent).is_ok() {
        mesh_entities.push(tree_root_ent);
    }
    for desc in children_q.iter_descendants(tree_root_ent) {
        if mesh_q.get(desc).is_ok() {
            mesh_entities.push(desc);
        }
    }
    if mesh_entities.is_empty() {
        return;
    }

    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    let mut max_r_xz = 0.0_f32;

    for &ent in &mesh_entities {
        let Ok((mesh_h, gtf)) = mesh_q.get(ent) else {
            continue;
        };
        let Some(mesh) = meshes.get(&mesh_h.0) else {
            continue;
        };
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        for p in positions {
            let wp = gtf.transform_point(Vec3::from(*p));
            if wp.y < min_y {
                min_y = wp.y;
            }
            if wp.y > max_y {
                max_y = wp.y;
            }
            let r_xz = Vec2::new(wp.x - tree_center_xz.x, wp.z - tree_center_xz.y).length();
            if r_xz > max_r_xz {
                max_r_xz = r_xz;
            }
        }
    }

    if !min_y.is_finite() || !max_y.is_finite() || max_y <= min_y + 0.1 {
        return;
    }

    let total_h = (max_y - min_y).max(0.5);
    tree_v.measured_min_y = Some(min_y);
    tree_v.measured_max_y = Some(max_y);
    tree_v.measured_canopy_radius = Some(max_r_xz.clamp(1.0, 5.2));

    // ۲. کلون کردن مش‌ها و محاسبه وزن خم‌شدن برای هر ورتکس:
    // ۱/۴ پایینی درخت (ریشه و پایین تنه: norm_y <= 0.25) وزن دقیقاً 0.0 دارد و اصلاً تکان نمی‌خورد!
    // ۳/۴ بالایی درخت (norm_y از 0.25 تا 1.0) با منحنی نرم درجه‌دو (u * u) شلاق می‌خورد و می‌لرزد.
    for &ent in &mesh_entities {
        let Ok((mut mesh_h, gtf)) = mesh_q.get_mut(ent) else {
            continue;
        };
        let orig_handle = mesh_h.0.clone();
        let Some(orig_mesh) = meshes.get(&orig_handle) else {
            continue;
        };
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            orig_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };

        let base_positions = positions.clone();
        let mut bend_weights = Vec::with_capacity(base_positions.len());
        for p in &base_positions {
            let wp = gtf.transform_point(Vec3::from(*p));
            let norm_y = ((wp.y - min_y) / total_h).clamp(0.0, 1.0);
            let u = ((norm_y - 0.25) / 0.75).clamp(0.0, 1.0);
            bend_weights.push(u * u);
        }

        let mat3 = Mat3::from(gtf.affine().matrix3);
        let det = mat3.determinant();
        let world_to_local_dir = if det.abs() > 1e-6 {
            mat3.inverse()
        } else {
            Mat3::IDENTITY
        };

        let cloned_handle = meshes.add(orig_mesh.clone());
        mesh_h.0 = cloned_handle.clone();
        tree_v.active_clones.push(TreeShakeMeshClone {
            entity: ent,
            original_mesh: orig_handle,
            cloned_mesh: cloned_handle,
            base_positions,
            bend_weights,
            world_to_local_dir,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn update_tree_hit_shake_and_snow_system(
    mut commands: Commands,
    time: Res<Time>,
    config: Res<moba_shared::GameConfig>,
    world_opt: Option<Res<moba_shared::AuthoritativeWorldState>>,
    snow_state: Res<SnowAccumulationState>,
    mut inter: ResMut<SnowInteractionRuntimeState>,
    mut tree_impacts: ResMut<TreeImpactQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut spray_mats: ResMut<Assets<SnowSprayMaterial>>,
    mut pool: ResMut<VfxMaterialPool>,
    existing_particles_q: Query<(), With<SnowSprayParticleEntity>>,
    children_q: Query<&Children>,
    mut mesh_q: Query<(&mut Mesh3d, &GlobalTransform)>,
    mut trees_q: Query<(Entity, &mut TreeHitShakeVisual, &GlobalTransform), Without<Mesh3d>>,
) {
    if world_opt
        .as_ref()
        .is_some_and(|w| w.pause_phase != moba_shared::PausePhase::Running)
    {
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.1);
    let s_cfg = &config.weather.snow_accumulation;
    let si = &s_cfg.interaction;
    let is_snowy = s_cfg.enabled && si.enabled && snow_state.snow_amount >= si.min_snow_amount;
    let night_blend = snow_state.night_blend;
    let mut active_particles = existing_particles_q.iter().count();

    if is_snowy && inter.quad_mesh.is_none() {
        inter.quad_mesh = Some(meshes.add(Rectangle::new(1.0, 1.0)));
    }
    let quad_mesh_opt = inter.quad_mesh.clone();

    // ۱. اعمال ضربه تیر به نزدیک‌ترین درخت (لرزش ۳/۴ بالایی + پاشش برف از ارتفاع واقعی تاج)
    if !tree_impacts.0.is_empty() {
        let impacts: Vec<TreeImpactEvent> = tree_impacts.0.drain(..).collect();
        for ev in impacts {
            let mut best_dist_sq = f32::MAX;
            let mut best_ent: Option<Entity> = None;

            for (ent, tree_v, gtf) in &trees_q {
                let (_, _, world_pos) = gtf.to_scale_rotation_translation();
                let dx = world_pos.x - ev.impact_pos.x;
                let dz = world_pos.z - ev.impact_pos.z;
                let d_sq = dx * dx + dz * dz;
                let max_r = tree_v
                    .measured_canopy_radius
                    .unwrap_or(tree_v.canopy_radius)
                    .max(tree_v.trunk_radius)
                    + 3.8;
                if d_sq <= max_r * max_r && d_sq < best_dist_sq {
                    best_dist_sq = d_sq;
                    best_ent = Some(ent);
                }
            }

            if let Some(target_ent) = best_ent {
                if let Ok((tree_ent, mut tree_v, gtf)) = trees_q.get_mut(target_ent) {
                    let (_, _, tree_origin_world) = gtf.to_scale_rotation_translation();
                    let tree_center_xz = Vec2::new(tree_origin_world.x, tree_origin_world.z);

                    let mut hit_dir_world = Vec3::new(ev.bullet_dir.x, 0.0, ev.bullet_dir.z).normalize_or_zero();
                    if hit_dir_world.length_squared() < 0.001 {
                        hit_dir_world = Vec3::new(
                            tree_origin_world.x - ev.impact_pos.x,
                            0.0,
                            tree_origin_world.z - ev.impact_pos.z,
                        )
                        .normalize_or_zero();
                    }
                    if hit_dir_world.length_squared() < 0.001 {
                        hit_dir_world = Vec3::Z;
                    }

                    // کلون موقت مش و اندازه‌گیری دقیق ارتفاع واقعی درخت از ورتکس‌های GLB
                    ensure_tree_shake_mesh_clones(
                        tree_ent,
                        &mut tree_v,
                        tree_center_xz,
                        &children_q,
                        &mut mesh_q,
                        &mut meshes,
                    );

                    // دامنه خم‌شدن نوک تاج درخت بر حسب متر در فضای جهان (واضح و محسوس، بدون تکان خوردن ریشه)
                    let impulse_m = 0.42 * ev.strength;
                    tree_v.amplitude = (tree_v.amplitude * 0.55 + impulse_m).min(0.78);
                    tree_v.elapsed = 0.0;
                    tree_v.hit_dir_world = hit_dir_world;
                    tree_v.aftershock_snow_timer = 0.42;
                    tree_v.aftershock_drop_accum = 0.0;

                    if is_snowy {
                        if let Some(ref quad_mesh) = quad_mesh_opt {
                            // محاسبه دقیق بازه ارتفاع شاخه‌ها و تاج بر اساس ورتکس‌های واقعی درخت
                            let (min_y, max_y) = match (tree_v.measured_min_y, tree_v.measured_max_y) {
                                (Some(lo), Some(hi)) if hi > lo + 0.5 => (lo, hi),
                                _ => {
                                    // fallback ایمن: در config.ron مکان درخت در مرکز عمودی آن است
                                    let half_h = (tree_v.trunk_height * 0.5).clamp(1.8, 5.5);
                                    (tree_origin_world.y - half_h, tree_origin_world.y + half_h)
                                }
                            };
                            let h = (max_y - min_y).max(1.5);
                            let canopy_min_y = min_y + h * 0.36;
                            let canopy_max_y = min_y + h * 0.88;
                            let canopy_rad = tree_v
                                .measured_canopy_radius
                                .unwrap_or_else(|| tree_v.canopy_radius.clamp(1.2, 3.8));

                            let impact_cnt = if ev.strength > 1.2 { 10 } else { 7 };
                            let canopy_cnt = if ev.strength > 1.2 { 24 } else { 18 };
                            spawn_tree_snow_falloff_burst(
                                &mut commands,
                                &mut spray_mats,
                                &mut pool,
                                quad_mesh,
                                &config,
                                &mut inter,
                                night_blend,
                                tree_center_xz,
                                canopy_min_y,
                                canopy_max_y,
                                canopy_rad,
                                ev.impact_pos,
                                hit_dir_world,
                                impact_cnt,
                                canopy_cnt,
                                &mut active_particles,
                            );
                        }
                    }
                }
            }
        }
    }

    // ۲. انیمیشن خم‌شدن میرا برای ۳/۴ بالایی درخت + بازگرداندن مش اشتراکی پس از توقف لرزش
    for (_, mut tree_v, gtf) in &mut trees_q {
        if tree_v.amplitude <= 0.0004 && tree_v.active_clones.is_empty() {
            continue;
        }
        tree_v.elapsed += dt;
        let t = tree_v.elapsed;
        let decay = (-5.2 * t).exp();
        let current_env = tree_v.amplitude * decay;

        if current_env < 0.002 && t > 0.32 {
            // بازگرداندن مش اصلی (حفظ کامل GPU Instancing و آزادسازی مش موقت)
            for clone_rec in tree_v.active_clones.drain(..) {
                if let Ok((mut mesh_h, _)) = mesh_q.get_mut(clone_rec.entity) {
                    mesh_h.0 = clone_rec.original_mesh;
                }
                meshes.remove(&clone_rec.cloned_mesh);
            }
            tree_v.amplitude = 0.0;
            tree_v.aftershock_snow_timer = 0.0;
            continue;
        }

        let dir = if tree_v.hit_dir_world.length_squared() > 0.001 {
            tree_v.hit_dir_world
        } else {
            Vec3::Z
        };
        let side_dir = Vec3::Y.cross(dir).normalize_or_zero();

        let primary_wave = (t * 22.0).sin() * current_env;
        let cross_wave = (t * 42.0 + 0.85).sin() * tree_v.amplitude * (-6.8 * t).exp() * 0.34;
        // افت عمودی بسیار ملایم هنگام خم شدن زیاد تاج برای واقعی‌تر شدن انحنا
        let arc_drop = -(primary_wave.abs() * 0.14);
        let disp_world = dir * primary_wave + side_dir * cross_wave + Vec3::Y * arc_drop;

        for clone_rec in &tree_v.active_clones {
            let disp_local = clone_rec.world_to_local_dir * disp_world;
            if let Some(mut mesh) = meshes.get_mut(&clone_rec.cloned_mesh) {
                if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
                {
                    for ((dst, src), &w) in positions
                        .iter_mut()
                        .zip(clone_rec.base_positions.iter())
                        .zip(clone_rec.bend_weights.iter())
                    {
                        if w > 0.0 {
                            dst[0] = src[0] + disp_local.x * w;
                            dst[1] = src[1] + disp_local.y * w;
                            dst[2] = src[2] + disp_local.z * w;
                        }
                    }
                }
            }
        }

        // ریزش پس‌لرزه‌ای برف از ارتفاع واقعی تاج حین ادامه لرزش در زمستان
        if is_snowy && tree_v.aftershock_snow_timer > 0.0 {
            tree_v.aftershock_snow_timer = (tree_v.aftershock_snow_timer - dt).max(0.0);
            tree_v.aftershock_drop_accum += dt;
            if tree_v.aftershock_drop_accum >= 0.085 {
                tree_v.aftershock_drop_accum = 0.0;
                if let Some(ref quad_mesh) = quad_mesh_opt {
                    let (_, _, tree_origin_world) = gtf.to_scale_rotation_translation();
                    let tree_center_xz = Vec2::new(tree_origin_world.x, tree_origin_world.z);
                    let (min_y, max_y) = match (tree_v.measured_min_y, tree_v.measured_max_y) {
                        (Some(lo), Some(hi)) if hi > lo + 0.5 => (lo, hi),
                        _ => {
                            let half_h = (tree_v.trunk_height * 0.5).clamp(1.8, 5.5);
                            (tree_origin_world.y - half_h, tree_origin_world.y + half_h)
                        }
                    };
                    let h = (max_y - min_y).max(1.5);
                    let canopy_min_y = min_y + h * 0.36;
                    let canopy_max_y = min_y + h * 0.88;
                    let canopy_rad = tree_v
                        .measured_canopy_radius
                        .unwrap_or_else(|| tree_v.canopy_radius.clamp(1.2, 3.8));
                    spawn_tree_snow_falloff_burst(
                        &mut commands,
                        &mut spray_mats,
                        &mut pool,
                        quad_mesh,
                        &config,
                        &mut inter,
                        night_blend,
                        tree_center_xz,
                        canopy_min_y,
                        canopy_max_y,
                        canopy_rad,
                        Vec3::new(tree_center_xz.x, (canopy_min_y + canopy_max_y) * 0.5, tree_center_xz.y),
                        Vec3::ZERO,
                        0,
                        4,
                        &mut active_particles,
                    );
                }
            }
        }
    }
}
// =============================================================================
// Canopy Stalker — Multi-Layer 3D WESL Buff/Debuff & Burst/Vine VFX Systems
// (Zero text / zero HUD badges — purely visual, conceptual & lightweight)
// =============================================================================

#[derive(Component)]
struct CanopyCamoHeroVfx {
    slot_index: usize,
    part: u8,
}

#[derive(Component)]
struct CanopySplinterDebuffHeroVfx {
    slot_index: usize,
    part: u8,
}

#[derive(Component)]
struct CanopySplinterConeVfx {
    timer: Timer,
    mat: Handle<CanopySplinterConeMaterial>,
}

#[derive(Component)]
struct CanopyVineTetherVfx {
    timer: Timer,
    mat: Handle<CanopyVineMaterial>,
}

#[allow(clippy::too_many_arguments)]
fn sync_canopy_stalker_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut camo_mats: ResMut<Assets<CanopyCamoBuffMaterial>>,
    mut debuff_mats: ResMut<Assets<CanopySplinterDebuffMaterial>>,
    mut camo_q: Query<
        (Entity, &CanopyCamoHeroVfx, &mut Transform, &MeshMaterial3d<CanopyCamoBuffMaterial>),
        Without<CanopySplinterDebuffHeroVfx>,
    >,
    mut debuff_q: Query<
        (Entity, &CanopySplinterDebuffHeroVfx, &mut Transform, &MeshMaterial3d<CanopySplinterDebuffMaterial>),
        Without<CanopyCamoHeroVfx>,
    >,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<Mesh>, Handle<Mesh>)>>,
) {
    let (camo_shroud_mesh, camo_ground_mesh, thorn_torus_mesh, bramble_ground_mesh) =
        cached_meshes.get_or_insert_with(|| {
            (
                meshes.add(Cylinder::new(0.62, 1.55).mesh().resolution(20).segments(1)),
                meshes.add(Plane3d::default().mesh().size(2.25, 2.25)),
                meshes.add(Torus::new(0.42, 0.58).mesh().minor_resolution(10).major_resolution(24)),
                meshes.add(Plane3d::default().mesh().size(2.15, 2.15)),
            )
        });
    let camo_shroud_mesh = camo_shroud_mesh.clone();
    let camo_ground_mesh = camo_ground_mesh.clone();
    let thorn_torus_mesh = thorn_torus_mesh.clone();
    let bramble_ground_mesh = bramble_ground_mesh.clone();
    let t = time.elapsed_secs();

    // --- 1. Canopy Rush / Camo Buff (Swirling Leaf-Veil Shroud + Forest Wind-Trail Ground Ring) ---
    let mut existing_camo: Vec<(usize, u8)> = Vec::new();
    for (ent, vfx, mut tf, mat_h) in &mut camo_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let Some(h) = hero_opt.filter(|h| !h.is_dead && h.canopy_camo_frac > 0.001) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        existing_camo.push((vfx.slot_index, vfx.part));
        if vfx.part == 0 {
            let bob = (t * 4.5 + h.slot_index as f32).sin() * 0.05;
            tf.translation = h.pos + Vec3::Y * (0.95 * h.hero_scale + bob);
            tf.rotation = Quat::from_rotation_y(t * 2.4);
            tf.scale = Vec3::splat(h.hero_scale);
        } else {
            tf.translation = h.pos + Vec3::Y * 0.06;
            tf.rotation = Quat::from_rotation_y(-t * 3.1);
            tf.scale = Vec3::splat(h.hero_scale);
        }
        if let Some(mut mat) = camo_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = h.canopy_camo_frac;
        }
    }

    for h in &sync.heroes {
        if h.is_dead || h.canopy_camo_frac <= 0.001 {
            continue;
        }
        if !existing_camo.contains(&(h.slot_index, 0)) {
            let mat = camo_mats.add(CanopyCamoBuffMaterial {
                uniforms: CanopyCamoBuffUniforms {
                    params: Vec4::new(t, 0.0, h.canopy_camo_frac, 0.0),
                    leaf_color: Vec4::new(0.22, 0.90, 0.48, 1.0),
                    wind_color: Vec4::new(0.58, 1.0, 0.78, 1.0),
                },
            });
            commands.spawn((
                CanopyCamoHeroVfx { slot_index: h.slot_index, part: 0 },
                Mesh3d(camo_shroud_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (0.95 * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
        if !existing_camo.contains(&(h.slot_index, 1)) {
            let mat = camo_mats.add(CanopyCamoBuffMaterial {
                uniforms: CanopyCamoBuffUniforms {
                    params: Vec4::new(t, 1.0, h.canopy_camo_frac, 0.0),
                    leaf_color: Vec4::new(0.20, 0.86, 0.44, 1.0),
                    wind_color: Vec4::new(0.54, 0.98, 0.74, 1.0),
                },
            });
            commands.spawn((
                CanopyCamoHeroVfx { slot_index: h.slot_index, part: 1 },
                Mesh3d(camo_ground_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * 0.06)
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
    }

    // --- 2. Splintered Slow Debuff (Orbiting Jagged Thorn Crown + Contracting Bramble Snare Ring) ---
    let mut existing_debuff: Vec<(usize, u8)> = Vec::new();
    for (ent, vfx, mut tf, mat_h) in &mut debuff_q {
        let hero_opt = sync.heroes.iter().find(|h| h.slot_index == vfx.slot_index);
        let Some(h) = hero_opt.filter(|h| !h.is_dead && h.splinter_slow_frac > 0.001) else {
            safe_despawn(&mut commands, ent);
            continue;
        };
        existing_debuff.push((vfx.slot_index, vfx.part));
        if vfx.part == 0 {
            tf.translation = h.pos + Vec3::Y * (1.02 * h.hero_scale);
            tf.rotation = Quat::from_rotation_y(-t * 3.8)
                * Quat::from_rotation_x((t * 4.0).sin() * 0.14);
            tf.scale = Vec3::splat(h.hero_scale);
        } else {
            tf.translation = h.pos + Vec3::Y * 0.07;
            tf.rotation = Quat::from_rotation_y(t * 1.4);
            tf.scale = Vec3::splat(h.hero_scale);
        }
        if let Some(mut mat) = debuff_mats.get_mut(&mat_h.0) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.z = h.splinter_slow_frac;
        }
    }

    for h in &sync.heroes {
        if h.is_dead || h.splinter_slow_frac <= 0.001 {
            continue;
        }
        if !existing_debuff.contains(&(h.slot_index, 0)) {
            let mat = debuff_mats.add(CanopySplinterDebuffMaterial {
                uniforms: CanopySplinterDebuffUniforms {
                    params: Vec4::new(t, 0.0, h.splinter_slow_frac, 0.0),
                    thorn_color: Vec4::new(0.86, 0.54, 0.22, 1.0),
                    ember_color: Vec4::new(1.0, 0.36, 0.16, 1.0),
                },
            });
            commands.spawn((
                CanopySplinterDebuffHeroVfx { slot_index: h.slot_index, part: 0 },
                Mesh3d(thorn_torus_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * (1.02 * h.hero_scale))
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
        if !existing_debuff.contains(&(h.slot_index, 1)) {
            let mat = debuff_mats.add(CanopySplinterDebuffMaterial {
                uniforms: CanopySplinterDebuffUniforms {
                    params: Vec4::new(t, 1.0, h.splinter_slow_frac, 0.0),
                    thorn_color: Vec4::new(0.76, 0.44, 0.18, 1.0),
                    ember_color: Vec4::new(1.0, 0.32, 0.14, 1.0),
                },
            });
            commands.spawn((
                CanopySplinterDebuffHeroVfx { slot_index: h.slot_index, part: 1 },
                Mesh3d(bramble_ground_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(h.pos + Vec3::Y * 0.07)
                    .with_scale(Vec3::splat(h.hero_scale)),
                NotShadowCaster,
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_canopy_burst_and_vine_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut canopy_q: ResMut<CanopyVfxQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut cone_mats: ResMut<Assets<CanopySplinterConeMaterial>>,
    mut vine_mats: ResMut<Assets<CanopyVineMaterial>>,
    mut active_cones: Query<(Entity, &mut CanopySplinterConeVfx)>,
    mut active_vines: Query<(Entity, &mut CanopyVineTetherVfx)>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
) {
    let (cone_plane_mesh, vine_cyl_mesh) = cached_meshes.get_or_insert_with(|| {
        (
            meshes.add(Plane3d::default().mesh().size(1.0, 1.0)),
            meshes.add(Cylinder::new(0.085, 1.0).mesh().resolution(10).segments(1)),
        )
    });
    let cone_plane_mesh = cone_plane_mesh.clone();
    let vine_cyl_mesh = vine_cyl_mesh.clone();
    let dt = time.delta();
    let t = time.elapsed_secs();

    // Spawn pending directional Splinter Cone bursts
    for req in canopy_q.bursts.drain(..) {
        let flat_dir = Vec3::new(req.dir.x, 0.0, req.dir.z).normalize_or_zero();
        let fwd = if flat_dir.length_squared() > 1e-4 { flat_dir } else { Vec3::Z };
        let yaw = fwd.x.atan2(fwd.z);
        let center = req.origin + fwd * (req.range * 0.5) + Vec3::Y * 0.55;
        let width = (req.range * 2.0 * req.half_angle_rad.tan()).max(req.range * 0.85);
        let mat = cone_mats.add(CanopySplinterConeMaterial {
            uniforms: CanopySplinterConeUniforms {
                params: Vec4::new(0.0, req.half_angle_rad, req.splinter_count as f32, t),
                bark_color: Vec4::new(0.86, 0.58, 0.26, 1.0),
                sap_color: Vec4::new(0.28, 0.98, 0.52, 1.0),
            },
        });
        commands.spawn((
            CanopySplinterConeVfx {
                timer: Timer::from_seconds(0.42, TimerMode::Once),
                mat: mat.clone(),
            },
            Mesh3d(cone_plane_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::new(width, 1.0, req.range)),
            NotShadowCaster,
        ));
        commands.spawn((
            PointLight {
                color: Color::srgb(0.45, 0.95, 0.42),
                intensity: 340_000.0,
                range: req.range * 1.15,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(req.origin + Vec3::Y * 1.1),
            OneShotLightFade {
                timer: Timer::from_seconds(0.24, TimerMode::Once),
                initial_intensity: 340_000.0,
            },
        ));
    }

    // Spawn pending Bark-Hook living vine tethers
    for req in canopy_q.vines.drain(..) {
        let delta = req.end - req.start;
        let len = delta.length().max(0.25);
        let dir = delta / len;
        let mid = (req.start + req.end) * 0.5;
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        let dur = req.duration_secs.max(0.28);
        let mat = vine_mats.add(CanopyVineMaterial {
            uniforms: CanopyVineUniforms {
                params: Vec4::new(t, 0.0, len, 0.0),
                vine_color: Vec4::new(0.18, 0.78, 0.36, 1.0),
                pulse_color: Vec4::new(0.56, 1.0, 0.68, 1.0),
            },
        });
        commands.spawn((
            CanopyVineTetherVfx {
                timer: Timer::from_seconds(dur, TimerMode::Once),
                mat: mat.clone(),
            },
            Mesh3d(vine_cyl_mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(mid)
                .with_rotation(rot)
                .with_scale(Vec3::new(1.0, len, 1.0)),
            NotShadowCaster,
        ));
    }

    // Tick active splinter cones
    for (ent, mut vfx) in &mut active_cones {
        vfx.timer.tick(dt);
        if let Some(mut mat) = cone_mats.get_mut(&vfx.mat) {
            mat.uniforms.params.x = vfx.timer.fraction();
            mat.uniforms.params.w = t;
        }
        if vfx.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }

    // Tick active vine tethers
    for (ent, mut vfx) in &mut active_vines {
        vfx.timer.tick(dt);
        if let Some(mut mat) = vine_mats.get_mut(&vfx.mat) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.y = vfx.timer.fraction();
        }
        if vfx.timer.is_finished() {
            safe_despawn(&mut commands, ent);
        }
    }
}

// =============================================================================
// سیستم‌های VFX اختصاصی هیروی Polarity Engineer (بدون متن / تماماً شیدر چندلایه WESL)
// =============================================================================

#[derive(Component)]
struct PolarityAuraVfxEntity {
    target_key: u64,
    part: u8,
    mat: Handle<PolarityChargeAuraMaterial>,
}

#[derive(Component)]
struct PolarityFluxArcVfxEntity {
    elapsed: f32,
    duration: f32,
    mat: Handle<PolarityFluxArcMaterial>,
}

#[derive(Component)]
struct GaussOverchargeVfxEntity {
    elapsed: f32,
    duration: f32,
    part: u8,
    radius: f32,
    mat: Handle<GaussOverchargeMaterial>,
}

#[allow(clippy::too_many_arguments)]
fn sync_polarity_engineer_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    sync: Res<TacticalAuraSyncState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut aura_mats: ResMut<Assets<PolarityChargeAuraMaterial>>,
    mut aura_q: Query<(Entity, &mut Transform, &PolarityAuraVfxEntity)>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
) {
    let t = time.elapsed_secs();
    let (body_mesh, disc_mesh) = cached_meshes
        .get_or_insert_with(|| {
            (
                meshes.add(Cylinder::new(0.68, 1.85).mesh().resolution(24).without_caps()),
                meshes.add(
                    Mesh::from(Rectangle::new(2.35, 2.35))
                        .rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                ),
            )
        })
        .clone();

    let pos_col = Vec4::new(1.0, 0.72, 0.14, 1.0);
    let neg_col = Vec4::new(0.16, 0.76, 1.0, 1.0);

    let mut active_targets: Vec<(u64, Vec3, f32, i8, f32)> = Vec::new();
    for h in &sync.heroes {
        if !h.is_dead && h.polarity_sign != 0 && h.polarity_frac > 0.001 {
            active_targets.push((1_000 + h.slot_index as u64, h.pos, h.hero_scale.max(0.75), h.polarity_sign, h.polarity_frac));
        }
    }
    for &(cid, cpos, csign, cfrac) in &sync.polarity_creeps {
        if csign != 0 && cfrac > 0.001 {
            active_targets.push((100_000 + cid, cpos, 0.82, csign, cfrac));
        }
    }

    let mut seen: Vec<(u64, u8)> = Vec::new();
    for (ent, mut tf, comp) in &mut aura_q {
        let Some(&(_, pos, scale, sign, frac)) = active_targets.iter().find(|(k, _, _, _, _)| *k == comp.target_key) else {
            commands.entity(ent).despawn();
            continue;
        };
        seen.push((comp.target_key, comp.part));
        if comp.part == 0 {
            tf.translation = pos + Vec3::Y * (1.02 * scale);
            tf.scale = Vec3::splat(scale);
        } else {
            tf.translation = pos + Vec3::Y * 0.08;
            tf.scale = Vec3::splat(scale);
        }
        if let Some(mut mat) = aura_mats.get_mut(&comp.mat) {
            mat.uniforms.params = Vec4::new(t, comp.part as f32, frac, sign as f32);
        }
    }

    for (key, pos, scale, sign, frac) in active_targets {
        for part in 0..2u8 {
            if seen.contains(&(key, part)) {
                continue;
            }
            let mat = aura_mats.add(PolarityChargeAuraMaterial {
                uniforms: PolarityChargeUniforms {
                    params: Vec4::new(t, part as f32, frac, sign as f32),
                    pos_color: pos_col,
                    neg_color: neg_col,
                },
            });
            let (mesh_h, tr) = if part == 0 {
                (body_mesh.clone(), Transform::from_translation(pos + Vec3::Y * (1.02 * scale)).with_scale(Vec3::splat(scale)))
            } else {
                (disc_mesh.clone(), Transform::from_translation(pos + Vec3::Y * 0.08).with_scale(Vec3::splat(scale)))
            };
            commands.spawn((
                Mesh3d(mesh_h),
                MeshMaterial3d(mat.clone()),
                tr,
                NotShadowCaster,
                PolarityAuraVfxEntity { target_key: key, part, mat },
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_polarity_arc_and_gauss_vfx_system(
    mut commands: Commands,
    time: Res<Time>,
    mut polarity_q: ResMut<PolarityVfxQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut arc_mats: ResMut<Assets<PolarityFluxArcMaterial>>,
    mut gauss_mats: ResMut<Assets<GaussOverchargeMaterial>>,
    mut active_arcs: Query<(Entity, &mut PolarityFluxArcVfxEntity)>,
    mut active_gauss: Query<(Entity, &mut Transform, &mut GaussOverchargeVfxEntity)>,
    mut cached_meshes: Local<Option<(Handle<Mesh>, Handle<Mesh>, Handle<Mesh>)>>,
) {
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let (arc_mesh, dome_mesh, ground_mesh) = cached_meshes
        .get_or_insert_with(|| {
            (
                meshes.add(Cylinder::new(0.14, 1.0).mesh().resolution(10).without_caps()),
                meshes.add(Sphere::new(1.0).mesh().uv(24, 14)),
                meshes.add(
                    Mesh::from(Rectangle::new(2.0, 2.0))
                        .rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                ),
            )
        })
        .clone();

    let pos_col = Vec4::new(1.0, 0.72, 0.14, 1.0);
    let neg_col = Vec4::new(0.16, 0.78, 1.0, 1.0);
    let surge_col = Vec4::new(0.85, 0.96, 1.0, 1.0);

    for req in polarity_q.arcs.drain(..) {
        let delta = req.end - req.start;
        let len = delta.length();
        if len < 0.05 {
            continue;
        }
        let mid = (req.start + req.end) * 0.5;
        let dir = delta / len;
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        let (dur, width_s, s_col, e_col) = if req.mode == 2 {
            (0.36, 2.1, pos_col, surge_col)
        } else if req.mode < 0 {
            (0.24, 1.35, neg_col, neg_col)
        } else {
            (0.22, 1.25, pos_col, neg_col)
        };
        let mat = arc_mats.add(PolarityFluxArcMaterial {
            uniforms: PolarityFluxArcUniforms {
                params: Vec4::new(t, 0.0, len, req.mode as f32),
                start_color: s_col,
                end_color: e_col,
            },
        });
        commands.spawn((
            Mesh3d(arc_mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(mid)
                .with_rotation(rot)
                .with_scale(Vec3::new(width_s, len, width_s)),
            NotShadowCaster,
            PolarityFluxArcVfxEntity { elapsed: 0.0, duration: dur, mat },
        ));
    }

    for req in polarity_q.gauss_pulses.drain(..) {
        let boost = 1.0 + (req.detonated_count as f32 * 0.35).min(1.8);
        let dur = 0.62;
        for part in 0..2u8 {
            let mat = gauss_mats.add(GaussOverchargeMaterial {
                uniforms: GaussOverchargeUniforms {
                    params: Vec4::new(0.0, t, part as f32, boost),
                    core_color: Vec4::new(0.30, 0.84, 1.0, 1.0),
                    arc_color: Vec4::new(1.0, 0.80, 0.24, 1.0),
                },
            });
            let (m_h, tr) = if part == 0 {
                (
                    dome_mesh.clone(),
                    Transform::from_translation(req.pos + Vec3::Y * 0.45).with_scale(Vec3::splat(req.radius * 0.2)),
                )
            } else {
                (
                    ground_mesh.clone(),
                    Transform::from_translation(req.pos + Vec3::Y * 0.12).with_scale(Vec3::splat(req.radius)),
                )
            };
            commands.spawn((
                Mesh3d(m_h),
                MeshMaterial3d(mat.clone()),
                tr,
                NotShadowCaster,
                GaussOverchargeVfxEntity {
                    elapsed: 0.0,
                    duration: dur,
                    part,
                    radius: req.radius,
                    mat,
                },
            ));
        }
    }

    for (ent, mut inst) in &mut active_arcs {
        inst.elapsed += dt;
        let prog = (inst.elapsed / inst.duration.max(0.01)).clamp(0.0, 1.0);
        if inst.elapsed >= inst.duration {
            commands.entity(ent).despawn();
            continue;
        }
        if let Some(mut mat) = arc_mats.get_mut(&inst.mat) {
            mat.uniforms.params.x = t;
            mat.uniforms.params.y = prog;
        }
    }

    for (ent, mut tf, mut inst) in &mut active_gauss {
        inst.elapsed += dt;
        let prog = (inst.elapsed / inst.duration.max(0.01)).clamp(0.0, 1.0);
        if inst.elapsed >= inst.duration {
            commands.entity(ent).despawn();
            continue;
        }
        if inst.part == 0 {
            let s = inst.radius * (0.20 + 0.85 * prog.powf(0.55));
            tf.scale = Vec3::new(s, s * 0.62, s);
        }
        if let Some(mut mat) = gauss_mats.get_mut(&inst.mat) {
            mat.uniforms.params.x = prog;
            mat.uniforms.params.y = t;
        }
    }
}