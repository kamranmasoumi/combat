use crate::{
    fountain_regen_bonus_for_pos, steer_dir_around_obstacles, team_fountain_pos,
    try_buy_item, try_courier_deliver, try_take_all_stash_to_hero, ActiveWeaponSlot,
    AuthoritativeWorldState, ChronoEchoTarget, ClientInputCommand, CollisionGroups, CourierOrder,
    CustomPhysicsWorld, GameConfig, HeroWeaponDef, ItemsConfig, LaneId, LaneSoulOrbState,
    PlayerSlotState, TeamId, WeaponKind, GROUP_SOLDIER, GROUP_WORLD,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

// =============================================================================
// سیستم هوش مصنوعی ربات‌ها (معماری سه‌لایه: Director + Utility AI + Micro/Nav)
// بدون هیچ مقدار پیش‌فرض هاردکدشده: تمامی پارامترها از بخش bot_ai در config.ron خوانده می‌شوند.
// گام ۱ ارتقا: Last-Hit دقیق (Hold Fire)، Deny سرباز خودی، شکار/دنای گوی زرد با کلت،
// استفاده تاکتیکی از ویژگی‌های ویژه کلت هر هیرو و پوزیشن‌گیری پشت موج سرباز خودی.
// =============================================================================

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BotDifficulty {
    Easy,
    Medium,
    Hard,
}

impl BotDifficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            BotDifficulty::Easy => "Easy",
            BotDifficulty::Medium => "Medium",
            BotDifficulty::Hard => "Hard",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            BotDifficulty::Easy => "EASY",
            BotDifficulty::Medium => "MEDIUM",
            BotDifficulty::Hard => "HARD",
        }
    }

    pub fn cycle_next(self) -> Self {
        match self {
            BotDifficulty::Easy => BotDifficulty::Medium,
            BotDifficulty::Medium => BotDifficulty::Hard,
            BotDifficulty::Hard => BotDifficulty::Easy,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BotDifficultyProfile {
    pub decision_interval_secs: f32,
    pub aim_error_deg: f32,
    pub aim_lead_factor: f32,
    pub retreat_hp_ratio: f32,
    pub fountain_heal_target_ratio: f32,
    pub aggression: f32,
    pub last_hit_skill: f32,
    pub grenade_use_chance: f32,
    pub strafe_intensity: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BotConfig {
    pub director_interval_secs: f32,
    pub goal_hysteresis_bonus: f32,
    pub waypoint_reach_radius: f32,
    pub tower_safety_margin: f32,
    pub base_defense_alert_radius: f32,
    pub reload_ammo_ratio: f32,
    pub default_team_size: usize,
    pub shop_check_interval_secs: f32,
    pub default_build_order: Vec<String>,
    pub easy: BotDifficultyProfile,
    pub medium: BotDifficultyProfile,
    pub hard: BotDifficultyProfile,
}

impl BotConfig {
    pub fn profile(&self, difficulty: BotDifficulty) -> &BotDifficultyProfile {
        match difficulty {
            BotDifficulty::Easy => &self.easy,
            BotDifficulty::Medium => &self.medium,
            BotDifficulty::Hard => &self.hard,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BotGoal {
    RetreatToFountain,
    DefendBase,
    LaneFarm,
    FightHero,
    PushTurret,
    AttackAncient,
}

#[derive(Clone, Copy, Debug)]
struct AimDirective {
    pos: Vec3,
    is_enemy_hero: bool,
    hold_fire: bool,
    vertical_aim: bool,
    allow_grenade: bool,
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
enum LaneCreepDirective {
    /// هدف آماده ضربه آخر (Last-Hit دشمن یا Deny خودی) — شلیک فوری
    KillNow {
        pos: Vec3,
        is_deny: bool,
        use_pistol_override: bool,
    },
    /// هدف در آستانه مرگ است و سربازهای خودی/دشمن به آن شلیک می‌کنند — نشانه‌گیری و صبر (Hold Fire)
    HoldFireTrack {
        pos: Vec3,
        is_deny: bool,
    },
    /// هدف سالم است یا سرباز خودی زیر آستانه دنای است — ضربه‌زنی عادی برای آماده‌سازی
    ChipDown {
        pos: Vec3,
        is_deny: bool,
    },
}

#[derive(Clone, Debug)]
pub struct BotSlotBrain {
    pub is_bot: bool,
    pub assigned_lane: LaneId,
    pub current_goal: BotGoal,
    pub decision_timer: f32,
    pub strafe_sign: f32,
    pub strafe_timer: f32,
    pub last_seen_enemy_pos: Option<Vec3>,
    pub last_seen_enemy_age: f32,
    pub last_checked_pos: Vec3,
    pub stuck_check_timer: f32,
    pub unstuck_timer: f32,
    pub unstuck_dir: Vec3,
    pub unstuck_side: f32,
    pub lane_wp_idx: usize,
    pub smoothed_move_dir: Vec3,
    pub shop_timer: f32,
    pub rng_state: u32,
    /// قفل ضد نوسان تعویض سلاح (جلوگیری از سوییچ پشت‌سرهم بین سلاح اصلی و کلت)
    pub weapon_swap_lock_timer: f32,
    /// مدت زمان تعهد روی کلت هنگام اجرای کمبو/ویژگی ویژه کلت
    pub pistol_tactical_hold_timer: f32,
    /// شناسه گوی زردی که ربات در حال واکنش به آن است و تایمر واکنش انسانی
    pub tracked_orb_id: Option<u64>,
    pub orb_reaction_timer: f32,
    /// شناسه گوی زردی که ربات (به‌ویژه در درجه Easy) تصمیم گرفته از آن چشم‌پوشی کند
    pub ignored_orb_id: Option<u64>,
}

impl BotSlotBrain {
    fn new(is_bot: bool, lane: LaneId, start_pos: Vec3, seed: u32) -> Self {
        let side = if seed % 2 == 0 { 1.0 } else { -1.0 };
        Self {
            is_bot,
            assigned_lane: lane,
            current_goal: BotGoal::LaneFarm,
            decision_timer: 0.0,
            strafe_sign: side,
            strafe_timer: 0.75,
            last_seen_enemy_pos: None,
            last_seen_enemy_age: 0.0,
            last_checked_pos: start_pos,
            stuck_check_timer: 0.45,
            unstuck_timer: 0.0,
            unstuck_dir: Vec3::ZERO,
            unstuck_side: side,
            lane_wp_idx: 0,
            smoothed_move_dir: Vec3::ZERO,
            shop_timer: 1.0 + (seed % 10) as f32 * 0.15,
            rng_state: seed.max(1),
            weapon_swap_lock_timer: 0.0,
            pistol_tactical_hold_timer: 0.0,
            tracked_orb_id: None,
            orb_reaction_timer: 0.0,
            ignored_orb_id: None,
        }
    }

    fn next_rand_f32(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        ((self.rng_state >> 8) as f32) / ((1u32 << 24) as f32)
    }

    fn next_signed_f32(&mut self) -> f32 {
        self.next_rand_f32() * 2.0 - 1.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct BotTeamDirectorState {
    pub defense_target: Option<Vec3>,
    pub director_timer: f32,
}

#[derive(Resource, Clone, Debug)]
pub struct BotAiRuntime {
    pub enabled: bool,
    pub difficulty: BotDifficulty,
    pub human_slots: HashSet<usize>,
    pub slots: Vec<BotSlotBrain>,
    pub prev_hero_positions: Vec<Vec3>,
    pub hero_velocities: Vec<Vec3>,
    pub dawn_director: BotTeamDirectorState,
    pub dusk_director: BotTeamDirectorState,
    pub initialized: bool,
}

impl Default for BotAiRuntime {
    fn default() -> Self {
        Self {
            enabled: false,
            difficulty: BotDifficulty::Medium,
            human_slots: HashSet::new(),
            slots: Vec::new(),
            prev_hero_positions: Vec::new(),
            hero_velocities: Vec::new(),
            dawn_director: BotTeamDirectorState::default(),
            dusk_director: BotTeamDirectorState::default(),
            initialized: false,
        }
    }
}

impl BotAiRuntime {
    pub fn new_for_match(difficulty: BotDifficulty, human_slots: HashSet<usize>) -> Self {
        Self {
            enabled: true,
            difficulty,
            human_slots,
            slots: Vec::new(),
            prev_hero_positions: Vec::new(),
            hero_velocities: Vec::new(),
            dawn_director: BotTeamDirectorState::default(),
            dusk_director: BotTeamDirectorState::default(),
            initialized: false,
        }
    }

    pub fn ensure_initialized(&mut self, world: &AuthoritativeWorldState) {
        if self.initialized && self.slots.len() == world.players.len() {
            return;
        }
        let lane_cycle = [LaneId::Mid, LaneId::Top, LaneId::Bot, LaneId::Top, LaneId::Bot];
        let mut dawn_count = 0usize;
        let mut dusk_count = 0usize;
        self.slots.clear();
        self.prev_hero_positions.clear();
        self.hero_velocities.clear();
        for (slot_idx, p) in world.players.iter().enumerate() {
            let is_bot = !self.human_slots.contains(&slot_idx);
            let team_ord = match p.hero_team {
                TeamId::Dawn => {
                    let c = dawn_count;
                    dawn_count += 1;
                    c
                }
                TeamId::Dusk => {
                    let c = dusk_count;
                    dusk_count += 1;
                    c
                }
                TeamId::Neutral => slot_idx,
            };
            let lane = lane_cycle[team_ord % lane_cycle.len()];
            let seed = ((slot_idx as u32 + 1) * 7919) ^ world.rng_seed.wrapping_add(31337);
            self.slots
                .push(BotSlotBrain::new(is_bot, lane, p.soldier_pos, seed));
            self.prev_hero_positions.push(p.soldier_pos);
            self.hero_velocities.push(Vec3::ZERO);
        }
        self.initialized = true;
    }
}

/// سیستم Bevy جهت اجرا در سرور (لوکال یا اختصاصی) پیش از MobaPhysicsSet::Drive
pub fn step_bot_ai_system(
    time: Res<Time<Fixed>>,
    config: Res<GameConfig>,
    items_config: Res<ItemsConfig>,
    physics_world: Res<CustomPhysicsWorld>,
    mut world: ResMut<AuthoritativeWorldState>,
    mut bot_ai: ResMut<BotAiRuntime>,
) {
    if !bot_ai.enabled {
        return;
    }
    step_bot_ai(
        &config,
        &items_config,
        &physics_world,
        &mut world,
        &mut bot_ai,
        time.delta_secs(),
    );
}

/// گام کامل سه‌لایه هوش مصنوعی ربات‌ها برای تمام اسلات‌های ربات
pub fn step_bot_ai(
    config: &GameConfig,
    items_config: &ItemsConfig,
    physics_world: &CustomPhysicsWorld,
    world: &mut AuthoritativeWorldState,
    bot_ai: &mut BotAiRuntime,
    dt: f32,
) {
    if !bot_ai.enabled || world.players.is_empty() {
        return;
    }
    bot_ai.ensure_initialized(world);

    // به‌روزرسانی تخمین سرعت هر هیرو برای پیش‌بینی مسیر هدف (Aim Lead)
    let inv_dt = if dt > 1e-4 { 1.0 / dt } else { 0.0 };
    for (idx, p) in world.players.iter().enumerate() {
        let prev = bot_ai.prev_hero_positions[idx];
        let raw_vel = (p.soldier_pos - prev) * inv_dt;
        bot_ai.hero_velocities[idx] = bot_ai.hero_velocities[idx].lerp(raw_vel, 0.35);
        bot_ai.prev_hero_positions[idx] = p.soldier_pos;
    }

    // لایه ۱: استراتژیست تیم (بررسی خطر روی پایگاه / Ancient)
    update_team_director(config, world, TeamId::Dawn, &mut bot_ai.dawn_director, dt);
    update_team_director(config, world, TeamId::Dusk, &mut bot_ai.dusk_director, dt);

    // جمع‌آوری دیوارهای داینامیک (Tectonic Wall) برای دور زدن دقیق
    let dynamic_walls: Vec<(Vec2, Vec2, Quat, Quat, f32, f32)> = world
        .grenade_zones
        .iter()
        .filter(|z| {
            z.kind == crate::GrenadeZoneKind::TectonicWall && z.remaining_secs > 0.0 && z.hp > 0.0
        })
        .map(|z| {
            let center = Vec2::new(z.pos.x, z.pos.z);
            let half = Vec2::new(z.radius.max(0.5), (z.thickness * 0.5).max(0.25));
            let rot = Quat::from_rotation_y(z.yaw);
            let inv_rot = Quat::from_rotation_y(-z.yaw);
            (center, half, rot, inv_rot, z.pos.y, z.pos.y + z.height)
        })
        .collect();

    let bot_cfg = &config.bot_ai;
    let profile = bot_cfg.profile(bot_ai.difficulty).clone();
    let total_players = world.players.len();
    let hero_velocities_snap = bot_ai.hero_velocities.clone();

    for slot_idx in 0..total_players {
        if !bot_ai.slots[slot_idx].is_bot {
            continue;
        }
        if world.players[slot_idx].is_dead {
            let b = &mut bot_ai.slots[slot_idx];
            b.current_goal = BotGoal::LaneFarm;
            b.last_seen_enemy_pos = None;
            b.unstuck_timer = 0.0;
            b.stuck_check_timer = 0.45;
            b.lane_wp_idx = 0;
            b.smoothed_move_dir = Vec3::ZERO;
            b.last_checked_pos = world.players[slot_idx].soldier_pos;
            b.weapon_swap_lock_timer = 0.0;
            b.pistol_tactical_hold_timer = 0.0;
            b.tracked_orb_id = None;
            b.orb_reaction_timer = 0.0;
            b.ignored_orb_id = None;
            continue;
        }

        let my_team = world.players[slot_idx].hero_team;
        let defense_target = match my_team {
            TeamId::Dawn => bot_ai.dawn_director.defense_target,
            TeamId::Dusk => bot_ai.dusk_director.defense_target,
            TeamId::Neutral => None,
        };

        // لایه ۲: تصمیم‌گیری امتیازی (Utility AI) با ضریب ضد لرزش (Hysteresis)
        let brain = &mut bot_ai.slots[slot_idx];
        brain.decision_timer -= dt;
        brain.last_seen_enemy_age += dt;
        brain.weapon_swap_lock_timer = (brain.weapon_swap_lock_timer - dt).max(0.0);
        brain.pistol_tactical_hold_timer = (brain.pistol_tactical_hold_timer - dt).max(0.0);
        if brain.decision_timer <= 0.0 {
            brain.decision_timer = profile.decision_interval_secs;
            brain.current_goal =
                evaluate_bot_goal(config, world, slot_idx, brain, &profile, defense_target);
        }

        // لایه ۳: کنترلر لحظه‌ای ۶۰Hz، مسیریابی با دور زدن موانع/دیوارها و تولید ClientInputCommand
        let cmd = build_bot_input_command(
            config,
            physics_world,
            &dynamic_walls,
            &hero_velocities_snap,
            world,
            slot_idx,
            brain,
            &profile,
            defense_target,
            dt,
        );
        world.set_slot_input(slot_idx, cmd);

        // خرید خودکار آیتم‌ها بر اساس ترتیب بیلد در config.ron و ارسال پیک (Courier)
        bot_ai.slots[slot_idx].shop_timer -= dt;
        if bot_ai.slots[slot_idx].shop_timer <= 0.0 {
            bot_ai.slots[slot_idx].shop_timer = config.bot_ai.shop_check_interval_secs;
            step_bot_shopping(config, items_config, world, slot_idx);
        }
    }
}

fn active_weapon_def(me: &PlayerSlotState) -> &HeroWeaponDef {
    if me.active_weapon == ActiveWeaponSlot::Pistol {
        &me.hero_pistol
    } else {
        &me.hero_weapon
    }
}

fn weapon_single_shot_damage(w: &HeroWeaponDef) -> f32 {
    if matches!(w.weapon_kind, WeaponKind::ElectricBeam | WeaponKind::FlameBeam) {
        (w.beam_dps * 0.28).max(12.0)
    } else {
        let pellets = w.pellets_per_shot.max(1) as f32;
        (w.damage * pellets).max(8.0)
    }
}

fn weapon_ammo_for_slot(me: &PlayerSlotState, slot: ActiveWeaponSlot) -> u32 {
    if me.active_weapon == slot {
        me.ammo_in_mag
    } else {
        me.other_weapon_ammo_in_mag
    }
}

fn bot_owns_item(world: &AuthoritativeWorldState, slot_idx: usize, item_id: &str) -> bool {
    let Some(p) = world.players.get(slot_idx) else {
        return false;
    };
    p.inventory.iter().any(|i| i.item_id == item_id)
        || p.stash.iter().any(|i| i.item_id == item_id)
        || p.courier_inventory.iter().any(|i| i.item_id == item_id)
}

fn step_bot_shopping(
    config: &GameConfig,
    items_config: &ItemsConfig,
    world: &mut AuthoritativeWorldState,
    slot_idx: usize,
) {
    let Some((my_gold, my_pos, my_team, inv_len, stash_len, courier_dead, courier_idle)) =
        world.players.get(slot_idx).map(|p| {
            (
                p.hero_gold,
                p.soldier_pos,
                p.hero_team,
                p.inventory.len(),
                p.stash.len(),
                p.courier_is_dead,
                p.courier_order == CourierOrder::Idle,
            )
        })
    else {
        return;
    };

    if inv_len + stash_len < items_config.max_inventory_slots + items_config.max_stash_slots
        && (inv_len < items_config.max_inventory_slots || stash_len == 0)
    {
        let mut chosen_to_buy: Option<String> = None;
        for target_id in &config.bot_ai.default_build_order {
            if bot_owns_item(world, slot_idx, target_id) {
                continue;
            }
            let Some(def) = items_config.get_item(target_id) else {
                continue;
            };
            if !def.recipe.is_empty() && my_gold < def.cost {
                for comp_id in &def.recipe {
                    if !bot_owns_item(world, slot_idx, comp_id) {
                        if let Some(comp_def) = items_config.get_item(comp_id) {
                            if my_gold >= comp_def.cost {
                                chosen_to_buy = Some(comp_id.clone());
                                break;
                            }
                        }
                    }
                }
                if chosen_to_buy.is_some() {
                    break;
                }
            }
            if my_gold >= def.cost {
                chosen_to_buy = Some(target_id.clone());
                break;
            }
            break;
        }

        if let Some(buy_id) = chosen_to_buy {
            try_buy_item(world, slot_idx, &buy_id, config, items_config);
        }
    }

    // تحویل کامل آیتم‌ها چه در Stash باشند و چه در اینونتوری کوریر مانده باشند
    let (has_stash, has_courier_items, can_dispatch_courier) = world
        .players
        .get(slot_idx)
        .map(|p| {
            (
                !p.stash.is_empty(),
                !p.courier_inventory.is_empty(),
                !p.courier_is_dead
                    && matches!(
                        p.courier_order,
                        CourierOrder::Idle | CourierOrder::ReturnToFountain
                    ),
            )
        })
        .unwrap_or((false, false, false));

    let in_fountain = fountain_regen_bonus_for_pos(config, my_team, my_pos) > 0.0;
    if has_stash && in_fountain {
        try_take_all_stash_to_hero(world, slot_idx, config, items_config);
    }
    if (has_stash || has_courier_items) && can_dispatch_courier {
        try_courier_deliver(world, slot_idx, config, items_config);
    }
    let _ = (courier_dead, courier_idle);
}

fn update_team_director(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    team: TeamId,
    director: &mut BotTeamDirectorState,
    dt: f32,
) {
    director.director_timer -= dt;
    if director.director_timer > 0.0 {
        return;
    }
    director.director_timer = config.bot_ai.director_interval_secs;

    let Some(ancient) = world.ancients.iter().find(|a| a.team == team && !a.is_dead) else {
        director.defense_target = None;
        return;
    };
    let alert_r = config.bot_ai.base_defense_alert_radius;
    let mut closest_threat: Option<(Vec3, f32)> = None;

    for (idx, p) in world.players.iter().enumerate() {
        if p.is_dead || p.hero_team == team || p.hero_team == TeamId::Neutral {
            continue;
        }
        if !world.is_slot_los_visible_to_team(team, idx) {
            continue;
        }
        let d = horizontal_dist(p.soldier_pos, ancient.pos);
        if d <= alert_r && closest_threat.map_or(true, |(_, best)| d < best) {
            closest_threat = Some((p.soldier_pos, d));
        }
    }

    if closest_threat.is_none() {
        for c in &world.creeps {
            if c.is_dead || c.team == team || c.team == TeamId::Neutral {
                continue;
            }
            if !world.is_creep_los_visible_to_team(team, c.id) {
                continue;
            }
            let d = horizontal_dist(c.pos, ancient.pos);
            if d <= alert_r * 0.85 && closest_threat.map_or(true, |(_, best)| d < best) {
                closest_threat = Some((c.pos, d));
            }
        }
    }

    director.defense_target = closest_threat.map(|(pos, _)| pos);
}

fn has_imminent_lane_objective(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    me: &PlayerSlotState,
    profile: &BotDifficultyProfile,
) -> bool {
    let my_pos = me.soldier_pos;
    let my_team = me.hero_team;
    let primary_range = me.hero_weapon.max_range;
    let pistol_range = me.hero_pistol.max_range;
    let kill_dmg = weapon_single_shot_damage(&me.hero_weapon);
    let kill_thresh = kill_dmg * (1.25 + 0.25 * (1.0 - profile.last_hit_skill));

    // گوی زرد قابل‌رؤیت در برد کلت
    if world.soul_orbs.iter().any(|orb| {
        orb.remaining_secs > 0.15
            && horizontal_dist(my_pos, orb.pos) <= pistol_range * 1.05
            && (world.demo_reveal_full_map || me.fog_of_war.is_world_pos_visible(config, orb.pos))
    }) {
        return true;
    }

    // سرباز دشمن آماده Last-Hit یا سرباز خودی آماده Deny
    for c in &world.creeps {
        if c.is_dead || c.camp_index.is_some() || c.team == TeamId::Neutral {
            continue;
        }
        if horizontal_dist(my_pos, c.pos) > primary_range * 1.05 {
            continue;
        }
        if c.team != my_team {
            if world.is_creep_los_visible_to_team(my_team, c.id) && c.hp <= kill_thresh {
                return true;
            }
        } else if profile.last_hit_skill >= 0.40
            && (c.hp / c.max_hp.max(1.0)) <= config.creeps.deny_hp_threshold_ratio
            && c.hp <= kill_thresh
        {
            return true;
        }
    }
    false
}

fn evaluate_bot_goal(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    slot_idx: usize,
    brain: &BotSlotBrain,
    profile: &BotDifficultyProfile,
    defense_target: Option<Vec3>,
) -> BotGoal {
    let me = &world.players[slot_idx];
    let my_pos = me.soldier_pos;
    let my_team = me.hero_team;
    let hp_ratio = (me.hero_hp / me.hero_max_hp.max(1.0)).clamp(0.0, 1.0);
    let hyst = config.bot_ai.goal_hysteresis_bonus;

    // قفل ماندن در چشمه تا رسیدن جان به حد هدف
    if brain.current_goal == BotGoal::RetreatToFountain
        && hp_ratio < profile.fountain_heal_target_ratio
    {
        return BotGoal::RetreatToFountain;
    }

    let mut best_goal = BotGoal::LaneFarm;
    let mut best_score = 0.42_f32;
    if brain.current_goal == BotGoal::LaneFarm {
        best_score += hyst;
    }

    // اگر در لاین یک Last-Hit، Deny یا گوی زرد فوری وجود دارد، امتیاز LaneFarm بالاتر می‌رود تا ربات بی‌دلیل آن را رها نکند
    let lane_objective_now = has_imminent_lane_objective(config, world, me, profile);
    if lane_objective_now {
        best_score += 0.16 * profile.last_hit_skill;
    }

    // ۱. امتیاز عقب‌نشینی به فانتین
    if hp_ratio <= profile.retreat_hp_ratio {
        let mut score = 0.92 + (profile.retreat_hp_ratio - hp_ratio);
        if brain.current_goal == BotGoal::RetreatToFountain {
            score += hyst;
        }
        if score > best_score {
            best_score = score;
            best_goal = BotGoal::RetreatToFountain;
        }
    }

    // ۲. امتیاز دفاع از پایگاه در صورت تهدید Ancient
    if let Some(def_pos) = defense_target {
        let dist_def = horizontal_dist(my_pos, def_pos);
        let proximity = (1.0 - (dist_def / 180.0).clamp(0.0, 0.65)).max(0.35);
        let mut score = 0.72 * proximity + 0.18;
        if brain.current_goal == BotGoal::DefendBase {
            score += hyst;
        }
        if score > best_score {
            best_score = score;
            best_goal = BotGoal::DefendBase;
        }
    }

    // ۳. امتیاز درگیری با هیروی دشمن (فقط دشمنان قابل‌رؤیت در مه جنگ تیم خودی)
    let weapon_range = me.hero_weapon.max_range;
    let mut nearest_enemy: Option<(f32, f32)> = None; // (dist, enemy_hp_ratio)
    for (other_idx, other) in world.players.iter().enumerate() {
        if other_idx == slot_idx
            || other.is_dead
            || other.hero_team == my_team
            || other.hero_team == TeamId::Neutral
        {
            continue;
        }
        if !world.is_slot_los_visible_to_team(my_team, other_idx) {
            continue;
        }
        let d = horizontal_dist(my_pos, other.soldier_pos);
        if d <= weapon_range * 1.35 && nearest_enemy.map_or(true, |(bd, _)| d < bd) {
            let e_hp = (other.hero_hp / other.hero_max_hp.max(1.0)).clamp(0.0, 1.0);
            nearest_enemy = Some((d, e_hp));
        }
    }
    if let Some((d, enemy_hp_ratio)) = nearest_enemy {
        let range_factor = (1.0 - (d / (weapon_range * 1.4)).clamp(0.0, 1.0)).max(0.2);
        // اگر دشمن کم‌جان است (فرصت کیل)، انگیزه درگیری بیشتر می‌شود؛ اما اگر در حال فارم هستیم و دشمن دور است، بی‌دلیل تعقیب نکنیم
        let kill_bonus = if enemy_hp_ratio < 0.35 { 0.22 } else { 0.0 };
        let laning_discipline = if lane_objective_now && d > weapon_range * 0.62 && enemy_hp_ratio > 0.35 {
            0.78
        } else {
            1.0
        };
        let mut score = ((0.44 + 0.32 * range_factor) * profile.aggression * hp_ratio.max(0.4)
            + kill_bonus)
            * laning_discipline;
        if brain.current_goal == BotGoal::FightHero {
            score += hyst;
        }
        if score > best_score {
            best_score = score;
            best_goal = BotGoal::FightHero;
        }
    }

    // ۴. امتیاز حمله به تاور دشمن (فقط وقتی Backdoor خاموش است و سرباز لاین خودی زیر تاور حضور دارد)
    if let Some(t_idx) = find_lane_enemy_turret(world, my_team, brain.assigned_lane, my_pos) {
        let t = &world.turrets[t_idx];
        if is_turret_attackable_by_team(config, world, my_team, t) {
            let d = horizontal_dist(my_pos, t.pos);
            if d <= weapon_range * 1.65 {
                let mut score = 0.68;
                if brain.current_goal == BotGoal::PushTurret {
                    score += hyst;
                }
                if score > best_score {
                    best_goal = BotGoal::PushTurret;
                }
            }
        }
    } else if let Some(anc) = world
        .ancients
        .iter()
        .find(|a| a.team != my_team && !a.is_dead && !a.is_invulnerable)
    {
        let d = horizontal_dist(my_pos, anc.pos);
        if d <= weapon_range * 2.0 {
            let mut score = 0.80;
            if brain.current_goal == BotGoal::AttackAncient {
                score += hyst;
            }
            if score > best_score {
                best_goal = BotGoal::AttackAncient;
            }
        }
    }

    best_goal
}

/// جستجوی بهترین گوی زرد قابل‌رؤیت برای شکار (تیم دشمن) یا Deny (تیم خودی)
fn find_best_visible_soul_orb<'a>(
    config: &GameConfig,
    physics_world: &CustomPhysicsWorld,
    world: &'a AuthoritativeWorldState,
    me: &PlayerSlotState,
    eye_origin: Vec3,
    max_range: f32,
) -> Option<&'a LaneSoulOrbState> {
    let mut best: Option<(&LaneSoulOrbState, f32)> = None;
    for orb in &world.soul_orbs {
        if orb.remaining_secs <= 0.08 {
            continue;
        }
        let d = horizontal_dist(me.soldier_pos, orb.pos);
        if d > max_range {
            continue;
        }
        if !world.demo_reveal_full_map && !me.fog_of_war.is_world_pos_visible(config, orb.pos) {
            continue;
        }
        if !is_shot_los_clear(physics_world, eye_origin, orb.pos) {
            continue;
        }
        // اولویت بالا برای گویی که زمان کمتری تا ناپدید شدن دارد؛ گوی دشمن (Secure) کمی بالاتر از Deny
        let team_bonus = if orb.creep_team != me.hero_team { -2.5 } else { 0.0 };
        let urgency = orb.remaining_secs * 5.0;
        let score = d * 0.45 + urgency + team_bonus;
        if best.map_or(true, |(_, bs)| score < bs) {
            best = Some((orb, score));
        }
    }
    best.map(|(orb, _)| orb)
}

/// بررسی اینکه آیا ربات برای شلیک به هیروی دشمن در حال حاضر باید به کلت سوییچ کند (یا روی کلت بماند)
/// تمام ویژگی‌های ویژه کلت هر هیرو + حالت تمام‌کننده هنگام خالی شدن خشاب سلاح اصلی را پوشش می‌دهد.
fn evaluate_pistol_combat_synergy(
    world: &AuthoritativeWorldState,
    me: &PlayerSlotState,
    enemy_idx: usize,
    enemy_dist: f32,
    profile: &BotDifficultyProfile,
) -> bool {
    let pistol = &me.hero_pistol;
    if enemy_dist > pistol.max_range * 0.94 {
        return false;
    }
    let pistol_ammo = weapon_ammo_for_slot(me, ActiveWeaponSlot::Pistol);
    if pistol_ammo == 0 {
        return false;
    }
    let Some(enemy) = world.players.get(enemy_idx) else {
        return false;
    };
    if enemy.is_dead {
        return false;
    }

    // ۱. حالت تمام‌کننده (Sidearm Finisher): سلاح اصلی در حال ریلود یا خالی است و دشمن در برد کلت است
    let primary_ammo = weapon_ammo_for_slot(me, ActiveWeaponSlot::Primary);
    let primary_unavailable = (me.active_weapon == ActiveWeaponSlot::Primary
        && (me.reload_remaining.is_some() || me.ammo_in_mag == 0))
        || (me.active_weapon == ActiveWeaponSlot::Pistol && primary_ammo == 0);
    let enemy_hp_ratio = (enemy.hero_hp / enemy.hero_max_hp.max(1.0)).clamp(0.0, 1.0);
    if primary_unavailable
        && (enemy.hero_hp <= pistol.damage * 4.5 || enemy_hp_ratio <= 0.40)
    {
        return true;
    }

    // در درجه سختی خیلی پایین، استفاده از کمبوهای تخصصی کلت محدودتر است تا حس طبیعی داشته باشد
    if profile.last_hit_skill < 0.35 && enemy_hp_ratio > 0.25 {
        return false;
    }

    let my_hp_ratio = (me.hero_hp / me.hero_max_hp.max(1.0)).clamp(0.0, 1.0);

    // ۲. انفجار فوری Chrono Echo روی دشمن (Chrono Snap Detonate)
    if pistol.on_hit_chrono_snap_detonate
        && world.chrono_echoes.iter().any(|echo| {
            echo.remaining_secs > 0.15
                && echo.stacks >= 1
                && matches!(echo.target, ChronoEchoTarget::Hero(idx) if idx == enemy_idx)
        })
    {
        return true;
    }

    // ۳. کشیدن دشمن طناب‌خورده (Harpoon Reel Pull)
    if pistol.on_hit_harpoon_reel_pull_ratio > 0.0
        && world.harpoon_tethers.iter().any(|t| {
            t.victim_slot == enemy_idx && t.remaining_secs > 0.2 && t.hp > 0.0
        })
    {
        return true;
    }

    // ۴. استک کردن باف Momentum برای تقویت دمیج سلاح اصلی و سرعت حرکت
    if pistol.on_hit_momentum_primary_dmg_pct_per_stack > 0.0 {
        let max_s = pistol.on_hit_momentum_max_stacks.max(1);
        if me.momentum_buff_stacks < max_s.min(2) || me.momentum_buff_remaining < 1.1 {
            return true;
        }
    }

    // ۵. فعال‌سازی زره دفاعی خودی (Stone Plating) هنگام دوئل
    if pistol.on_hit_self_armor_bonus > 0.0 && me.stone_plating_remaining < 0.85 {
        return true;
    }

    // ۶. فعال‌سازی Triage Heal / Stamina Restore هنگام کاهش جان و آماده بودن کولداون
    if pistol.on_hit_triage_heal > 0.0
        && my_hp_ratio < 0.75
        && me.triage_cleanse_cooldown_remaining <= 0.05
    {
        return true;
    }

    // ۷. پرایم کردن Static Conduit (سینرژی با ElectricBeam)
    if pistol.on_hit_static_bonus_dps_pct_per_stack > 0.0 {
        let max_s = pistol.on_hit_static_max_stacks.max(1);
        if enemy.static_conduit_stacks < max_s.min(2) || enemy.static_conduit_remaining < 0.9 {
            return true;
        }
    }

    // ۸. پرایم کردن Magnetic Lock (سینرژی با RicochetRail)
    if pistol.on_hit_magnetic_bounce_dmg_pct_per_stack > 0.0 {
        let max_s = pistol.on_hit_magnetic_max_stacks.max(1);
        if enemy.magnetic_lock_stacks < max_s.min(2) || enemy.magnetic_lock_remaining < 0.9 {
            return true;
        }
    }

    // ۹. استک کردن Blast Mark برای انفجار سنگین
    if pistol.on_hit_blast_mark_damage_per_stack > 0.0 {
        let max_s = pistol.on_hit_blast_mark_max_stacks.max(1);
        if enemy.blast_mark_stacks < max_s.min(2) || enemy.blast_mark_remaining < 0.8 {
            return true;
        }
    }

    // ۱۰. اعمال ضد-هیل (Cauterize)
    if pistol.on_hit_cauterize_per_stack > 0.0
        && (enemy_hp_ratio < 0.85 || enemy.bio_nano_heal_active)
        && (enemy.cauterize_stacks < pistol.on_hit_cauterize_max_stacks.max(1).min(2)
            || enemy.cauterize_remaining < 0.9)
    {
        return true;
    }

    // ۱۱. اعمال کندی (Pistol Slow) برای جلوگیری از فرار دشمن
    if pistol.on_hit_slow_per_stack > 0.0 && enemy.pistol_slow_remaining < 0.75 {
        return true;
    }

    // ۱۲. کاهش دمیج خروجی دشمن (Tremor)
    if pistol.on_hit_tremor_dmg_reduction_per_stack > 0.0
        && (enemy.tremor_stacks < pistol.on_hit_tremor_max_stacks.max(1).min(2)
            || enemy.tremor_remaining < 0.9)
    {
        return true;
    }

    // ۱۳. کوری موقت (Blackout Nearsight) یا لرزش نشانه (Override Jitter)
    if pistol.on_hit_blackout_nearsight_secs > 0.0 && enemy.nearsight_remaining < 0.55 {
        return true;
    }
    if pistol.on_hit_override_jitter_secs > 0.0 && enemy.aim_jitter_remaining < 0.55 {
        return true;
    }

    // ۱۴. سرقت دید (Vision Steal) یا تخلیه استامینا (Stamina Drain)
    if pistol.on_hit_vision_steal_per_stack > 0.0
        && (enemy.vision_steal_debuff_stacks < pistol.on_hit_vision_steal_max_stacks.max(1).min(2)
            || enemy.vision_steal_debuff_remaining < 0.9)
    {
        return true;
    }
    if pistol.on_hit_stamina_drain > 0.0
        && enemy.hero_stamina > enemy.hero_max_stamina * 0.45
        && enemy.stamina_drain_debuff_remaining < 0.75
    {
        return true;
    }

    false
}

/// یافتن هم‌تیمی زخمی برای هیروهایی که کلت درمانی (Ally Heal) دارند
fn find_wounded_allied_hero_for_pistol_heal(
    physics_world: &CustomPhysicsWorld,
    world: &AuthoritativeWorldState,
    slot_idx: usize,
    me: &PlayerSlotState,
    eye_origin: Vec3,
) -> Option<Vec3> {
    if me.hero_pistol.ally_heal_amount <= 0.0 {
        return None;
    }
    if weapon_ammo_for_slot(me, ActiveWeaponSlot::Pistol) == 0 {
        return None;
    }
    let max_range = me.hero_pistol.max_range * 0.94;
    let mut best: Option<(Vec3, f32)> = None;
    for (idx, ally) in world.players.iter().enumerate() {
        if idx == slot_idx || ally.is_dead || ally.hero_team != me.hero_team {
            continue;
        }
        let hp_ratio = (ally.hero_hp / ally.hero_max_hp.max(1.0)).clamp(0.0, 1.0);
        if hp_ratio >= 0.72 {
            continue;
        }
        let d = horizontal_dist(me.soldier_pos, ally.soldier_pos);
        if d > max_range {
            continue;
        }
        let aim_pt = ally.soldier_pos + Vec3::Y * 1.0;
        if !is_shot_los_clear(physics_world, eye_origin, aim_pt) {
            continue;
        }
        if best.map_or(true, |(_, best_hp)| hp_ratio < best_hp) {
            best = Some((aim_pt, hp_ratio));
        }
    }
    best.map(|(p, _)| p)
}

/// تصمیم‌گیری هوشمند Last-Hit (با Hold Fire)، Deny سرباز خودی و Override Creep در لاین
fn evaluate_lane_creep_directive(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    me: &PlayerSlotState,
    max_dist: f32,
    profile: &BotDifficultyProfile,
) -> Option<LaneCreepDirective> {
    let my_pos = me.soldier_pos;
    let my_team = me.hero_team;
    let primary_dmg = weapon_single_shot_damage(&me.hero_weapon);
    let kill_threshold = primary_dmg * (1.08 + 0.28 * (1.0 - profile.last_hit_skill));
    let hold_fire_upper = primary_dmg * (1.65 + 1.85 * profile.last_hit_skill);
    let deny_ratio = config.creeps.deny_hp_threshold_ratio;
    let pistol_override_ratio = me.hero_pistol.on_hit_override_creep_hp_ratio;
    let pistol_range = me.hero_pistol.max_range * 0.95;
    let can_pistol_override =
        pistol_override_ratio > 0.0 && weapon_ammo_for_slot(me, ActiveWeaponSlot::Pistol) > 0;

    let mut best_kill_enemy: Option<(Vec3, f32, bool)> = None; // (pos, score, use_pistol_override)
    let mut best_kill_deny: Option<(Vec3, f32)> = None;
    let mut best_hold_enemy: Option<(Vec3, f32)> = None;
    let mut best_hold_deny: Option<(Vec3, f32)> = None;
    let mut best_chip: Option<(Vec3, f32, bool)> = None; // (pos, score, is_deny)

    for c in &world.creeps {
        if c.is_dead || c.team == TeamId::Neutral {
            continue;
        }
        // در گام ۱، تمرکز LaneFarm روی سربازهای لاین (غیر از کمپ جنگل) است
        if c.camp_index.is_some() {
            continue;
        }
        let d = horizontal_dist(my_pos, c.pos);
        if d > max_dist {
            continue;
        }
        let aim_pos = c.pos + Vec3::Y * 0.85;
        let hp_ratio = (c.hp / c.max_hp.max(1.0)).clamp(0.0, 1.0);

        if c.team != my_team {
            if !world.is_creep_los_visible_to_team(my_team, c.id) {
                continue;
            }
            // بررسی قابلیت اجرای Override با کلت روی سرباز دشمن کم‌جان
            if can_pistol_override
                && d <= pistol_range
                && hp_ratio <= pistol_override_ratio
                && profile.last_hit_skill >= 0.45
            {
                let score = c.hp * 0.5 + d * 0.25;
                if best_kill_enemy.map_or(true, |(_, bs, _)| score < bs) {
                    best_kill_enemy = Some((aim_pos, score, true));
                }
                continue;
            }

            // ۱. آماده Last-Hit فوری!
            if c.hp <= kill_threshold {
                let score = c.hp + d * 0.25;
                if best_kill_enemy.map_or(true, |(_, bs, _)| score < bs) {
                    best_kill_enemy = Some((aim_pos, score, false));
                }
                continue;
            }

            // ۲. در پنجره Hold-Fire: سربازهای خودی کنارش هستند و به‌زودی وارد محدوده Last-Hit می‌شود
            let allied_hitting = has_allied_lane_creeps_near(world, my_team, c.pos, 15.0);
            if profile.last_hit_skill >= 0.45 && allied_hitting && c.hp <= hold_fire_upper {
                let score = c.hp + d * 0.2;
                if best_hold_enemy.map_or(true, |(_, bs)| score < bs) {
                    best_hold_enemy = Some((aim_pos, score));
                }
                continue;
            }

            // ۳. ضربه‌زنی عادی به سالم‌ترین/نزدیک‌ترین سرباز دشمن (وقتی جانش هنوز بالا است)
            let score = d + hp_ratio * 10.0;
            if best_chip.map_or(true, |(_, bs, _)| score < bs) {
                best_chip = Some((aim_pos, score, false));
            }
        } else {
            // سرباز لاین خودی: آیا زیر آستانه Deny قرار دارد؟
            if hp_ratio > deny_ratio || profile.last_hit_skill < 0.35 {
                continue;
            }
            if c.hp <= kill_threshold {
                let score = c.hp + d * 0.25;
                if best_kill_deny.map_or(true, |(_, bs)| score < bs) {
                    best_kill_deny = Some((aim_pos, score));
                }
            } else if profile.last_hit_skill >= 0.55 && c.hp <= hold_fire_upper {
                let score = c.hp + d * 0.2;
                if best_hold_deny.map_or(true, |(_, bs)| score < bs) {
                    best_hold_deny = Some((aim_pos, score));
                }
            } else if profile.last_hit_skill >= 0.60 {
                // کم کردن جان سرباز خودی زیر ۵۰٪ برای آماده کردن Deny وقتی هیچ Last-Hit فوری نیست
                let score = d + hp_ratio * 6.0 + 3.0;
                if best_chip.map_or(true, |(_, bs, _)| score < bs) {
                    best_chip = Some((aim_pos, score, true));
                }
            }
        }
    }

    if let Some((pos, _, use_pistol_override)) = best_kill_enemy {
        return Some(LaneCreepDirective::KillNow {
            pos,
            is_deny: false,
            use_pistol_override,
        });
    }
    if let Some((pos, _)) = best_kill_deny {
        return Some(LaneCreepDirective::KillNow {
            pos,
            is_deny: true,
            use_pistol_override: false,
        });
    }
    if let Some((pos, _)) = best_hold_enemy {
        return Some(LaneCreepDirective::HoldFireTrack {
            pos,
            is_deny: false,
        });
    }
    if let Some((pos, _)) = best_hold_deny {
        return Some(LaneCreepDirective::HoldFireTrack { pos, is_deny: true });
    }
    best_chip.map(|(pos, _, is_deny)| LaneCreepDirective::ChipDown { pos, is_deny })
}

/// محاسبه خط مقدم موج سربازهای لاین خودی و بردار عقب‌نشینی امن به سمت بیس خودی
fn compute_allied_wave_tether(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    lane: LaneId,
    my_pos: Vec3,
) -> (Option<Vec3>, Vec3) {
    let ordered = ordered_lane_waypoints(config, my_team, lane);
    let lane_back_dir = if let Some(ref wps) = ordered {
        let seg = nearest_lane_segment_index(wps, my_pos);
        let from = wps[(seg + 1).min(wps.len().saturating_sub(1))];
        let to = wps[seg];
        let v = Vec3::new(to.x - from.x, 0.0, to.z - from.z).normalize_or_zero();
        if v.length_squared() > 0.01 {
            v
        } else if let Some(fountain) = team_fountain_pos(config, my_team) {
            Vec3::new(fountain.x - my_pos.x, 0.0, fountain.z - my_pos.z).normalize_or_zero()
        } else {
            Vec3::NEG_Z
        }
    } else if let Some(fountain) = team_fountain_pos(config, my_team) {
        Vec3::new(fountain.x - my_pos.x, 0.0, fountain.z - my_pos.z).normalize_or_zero()
    } else {
        Vec3::NEG_Z
    };

    let lane_forward_dir = -lane_back_dir;
    let mut best_front_creep: Option<(Vec3, f32)> = None;

    for c in &world.creeps {
        if c.is_dead || c.camp_index.is_some() || c.team != my_team || c.lane != lane {
            continue;
        }
        let d = horizontal_dist(my_pos, c.pos);
        if d > 38.0 {
            continue;
        }
        // سربازی که در جهت پیشروی لاین جلوتر از بقیه است (خط مقدم موج خودی)
        let proj = Vec3::new(c.pos.x - my_pos.x, 0.0, c.pos.z - my_pos.z).dot(lane_forward_dir);
        if best_front_creep.map_or(true, |(_, bp)| proj > bp) {
            best_front_creep = Some((c.pos, proj));
        }
    }

    (best_front_creep.map(|(pos, _)| pos), lane_back_dir)
}

#[allow(clippy::too_many_arguments)]
fn build_bot_input_command(
    config: &GameConfig,
    physics_world: &CustomPhysicsWorld,
    dynamic_walls: &[(Vec2, Vec2, Quat, Quat, f32, f32)],
    hero_velocities: &[Vec3],
    world: &AuthoritativeWorldState,
    slot_idx: usize,
    brain: &mut BotSlotBrain,
    profile: &BotDifficultyProfile,
    defense_target: Option<Vec3>,
    dt: f32,
) -> ClientInputCommand {
    let me = &world.players[slot_idx];
    let my_pos = me.soldier_pos;
    let my_team = me.hero_team;
    let active_w = active_weapon_def(me);
    let weapon_range = active_w.max_range;
    let primary_range = me.hero_weapon.max_range;
    let pistol_range = me.hero_pistol.max_range;
    let proj_speed = active_w.projectile_speed.max(12.0);
    let eye_origin = my_pos + Vec3::Y * 1.25;

    let mut cmd = ClientInputCommand {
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
        aim_ray_origin: eye_origin,
        aim_ray_dir: me.soldier_facing_dir.normalize_or_zero(),
        has_aim_ray: false,
        client_muzzle_world_pos: None,
    };

    // اگر در خطر تاور دشمن بدون سرباز خودی هستیم، سریع از برد تاور خارج شو
    if let Some(escape_dir) = enemy_turret_danger_escape_dir(config, world, my_team, my_pos) {
        let safe_dir = steer_bot_movement_dir(
            config,
            physics_world,
            dynamic_walls,
            slot_idx,
            my_pos,
            escape_dir,
            None,
        );
        cmd.move_input = safe_dir;
        cmd.aim_ray_dir = safe_dir;
        cmd.has_aim_ray = true;
        return cmd;
    }

    let mut move_target: Option<Vec3> = None;
    let mut aim_directive: Option<AimDirective> = None;
    // سلاح مطلوب در این تیک (به‌صورت پیش‌فرض Primary، مگر گوی زرد یا تاکتیک کلت فعال شود)
    let mut desired_weapon = if brain.pistol_tactical_hold_timer > 0.0
        && weapon_ammo_for_slot(me, ActiveWeaponSlot::Pistol) > 0
    {
        ActiveWeaponSlot::Pistol
    } else {
        ActiveWeaponSlot::Primary
    };

    // =========================================================================
    // اولویت فراگیر در لاین/دفاع/فایت غیر بحرانی: شکار یا دنای گوی زرد (Soul Orb) با کلت
    // =========================================================================
    let mut handled_soul_orb = false;
    if brain.current_goal != BotGoal::RetreatToFountain {
        let orb_search_range = if config.creeps.soul_orb.pistol_only {
            pistol_range * 1.05
        } else {
            primary_range.max(pistol_range) * 1.05
        };
        let has_orb_ammo = if config.creeps.soul_orb.pistol_only {
            weapon_ammo_for_slot(me, ActiveWeaponSlot::Pistol) > 0
        } else {
            me.ammo_in_mag > 0 || me.other_weapon_ammo_in_mag > 0
        };

        if has_orb_ammo {
            if let Some(orb) =
                find_best_visible_soul_orb(config, physics_world, world, me, eye_origin, orb_search_range)
            {
                // بررسی اینکه آیا در این درجه سختی ربات اصلاً متوجه این گوی می‌شود یا خیر
                if brain.tracked_orb_id != Some(orb.id) && brain.ignored_orb_id != Some(orb.id) {
                    let contest_chance = (0.28 + 0.70 * profile.last_hit_skill).clamp(0.25, 0.98);
                    if brain.next_rand_f32() <= contest_chance {
                        brain.tracked_orb_id = Some(orb.id);
                        // تاخیر واکنش انسانی متناسب با درجه سختی: Easy ~0.55s، Medium ~0.28s، Hard ~0.10s
                        let base_react = (0.72 - 0.62 * profile.last_hit_skill).clamp(0.08, 0.70);
                        brain.orb_reaction_timer = base_react + brain.next_rand_f32() * 0.14;
                    } else {
                        brain.ignored_orb_id = Some(orb.id);
                    }
                }

                if brain.tracked_orb_id == Some(orb.id) {
                    brain.orb_reaction_timer = (brain.orb_reaction_timer - dt).max(0.0);
                    if brain.orb_reaction_timer <= 0.0 {
                        if config.creeps.soul_orb.pistol_only {
                            desired_weapon = ActiveWeaponSlot::Pistol;
                            brain.pistol_tactical_hold_timer =
                                brain.pistol_tactical_hold_timer.max(0.25);
                        }
                        let ready_to_shoot_orb = !config.creeps.soul_orb.pistol_only
                            || me.active_weapon == ActiveWeaponSlot::Pistol;
                        aim_directive = Some(AimDirective {
                            pos: orb.pos,
                            is_enemy_hero: false,
                            hold_fire: !ready_to_shoot_orb,
                            vertical_aim: true,
                            allow_grenade: false,
                        });
                        handled_soul_orb = true;
                    }
                }
            } else {
                brain.tracked_orb_id = None;
                brain.orb_reaction_timer = 0.0;
            }
        }
    }

    // =========================================================================
    // منطق اصلی بر اساس هدف (Goal) انتخاب‌شده توسط Utility AI
    // =========================================================================
    match brain.current_goal {
        BotGoal::RetreatToFountain => {
            desired_weapon = ActiveWeaponSlot::Primary;
            brain.pistol_tactical_hold_timer = 0.0;
            move_target = next_retreat_waypoint(
                config,
                my_team,
                brain.assigned_lane,
                my_pos,
                &mut brain.lane_wp_idx,
            );
        }
        BotGoal::DefendBase => {
            if let Some(def_pos) = defense_target {
                move_target = Some(def_pos);
            }
            if !handled_soul_orb {
                if let Some((e_idx, enemy_pos)) = find_best_visible_enemy_hero(
                    world,
                    slot_idx,
                    my_team,
                    my_pos,
                    primary_range * 1.2,
                ) {
                    let dist = horizontal_dist(my_pos, enemy_pos);
                    if evaluate_pistol_combat_synergy(world, me, e_idx, dist, profile) {
                        desired_weapon = ActiveWeaponSlot::Pistol;
                        brain.pistol_tactical_hold_timer =
                            brain.pistol_tactical_hold_timer.max(0.55);
                    }
                    let lead_pos = lead_target_pos(
                        my_pos,
                        enemy_pos,
                        hero_velocities[e_idx],
                        proj_speed,
                        profile.aim_lead_factor,
                    );
                    if is_shot_los_clear(physics_world, eye_origin, lead_pos) {
                        aim_directive = Some(AimDirective {
                            pos: lead_pos,
                            is_enemy_hero: true,
                            hold_fire: false,
                            vertical_aim: false,
                            allow_grenade: true,
                        });
                    } else {
                        move_target = Some(enemy_pos);
                    }
                } else if let Some(creep_pos) = find_best_visible_enemy_creep(
                    world,
                    my_team,
                    my_pos,
                    primary_range,
                    profile.last_hit_skill,
                    weapon_single_shot_damage(&me.hero_weapon),
                ) {
                    if is_shot_los_clear(physics_world, eye_origin, creep_pos) {
                        aim_directive = Some(AimDirective {
                            pos: creep_pos,
                            is_enemy_hero: false,
                            hold_fire: false,
                            vertical_aim: false,
                            allow_grenade: false,
                        });
                    } else {
                        move_target = Some(creep_pos);
                    }
                }
            }
        }
        BotGoal::FightHero => {
            if let Some((e_idx, enemy_pos)) = find_best_visible_enemy_hero(
                world,
                slot_idx,
                my_team,
                my_pos,
                primary_range * 1.45,
            ) {
                brain.last_seen_enemy_pos = Some(enemy_pos);
                brain.last_seen_enemy_age = 0.0;
                let dist = horizontal_dist(my_pos, enemy_pos);

                if !handled_soul_orb {
                    if evaluate_pistol_combat_synergy(world, me, e_idx, dist, profile) {
                        desired_weapon = ActiveWeaponSlot::Pistol;
                        brain.pistol_tactical_hold_timer =
                            brain.pistol_tactical_hold_timer.max(0.60);
                    } else if dist > pistol_range * 0.96 {
                        desired_weapon = ActiveWeaponSlot::Primary;
                        brain.pistol_tactical_hold_timer = 0.0;
                    }
                }

                let eff_range = if desired_weapon == ActiveWeaponSlot::Pistol {
                    pistol_range
                } else {
                    primary_range
                };
                let lead_pos = lead_target_pos(
                    my_pos,
                    enemy_pos,
                    hero_velocities[e_idx],
                    proj_speed,
                    profile.aim_lead_factor,
                );
                let los_clear = is_shot_los_clear(physics_world, eye_origin, lead_pos);
                if !handled_soul_orb && los_clear {
                    aim_directive = Some(AimDirective {
                        pos: lead_pos,
                        is_enemy_hero: true,
                        hold_fire: false,
                        vertical_aim: false,
                        allow_grenade: true,
                    });
                }
                if !los_clear || dist > eff_range * 0.78 {
                    move_target = Some(enemy_pos);
                } else {
                    // استریف جانبی هوشمند حین تبادل آتش (با بررسی مانع در مسیر استریف)
                    brain.strafe_timer -= dt;
                    if brain.strafe_timer <= 0.0 {
                        brain.strafe_timer = 0.55 + brain.next_rand_f32() * 0.65;
                        brain.strafe_sign = -brain.strafe_sign;
                    }
                    let to_e = Vec3::new(enemy_pos.x - my_pos.x, 0.0, enemy_pos.z - my_pos.z)
                        .normalize_or_zero();
                    let right = Vec3::new(-to_e.z, 0.0, to_e.x);
                    let desired_strafe = right * brain.strafe_sign;
                    let safe_strafe = steer_bot_movement_dir(
                        config,
                        physics_world,
                        dynamic_walls,
                        slot_idx,
                        my_pos,
                        desired_strafe,
                        None,
                    );
                    cmd.move_input =
                        (safe_strafe * profile.strafe_intensity).clamp_length_max(1.0);
                }
            } else if let Some(last_pos) = brain.last_seen_enemy_pos {
                if brain.last_seen_enemy_age < 2.5 {
                    move_target = Some(last_pos);
                } else {
                    move_target = next_lane_waypoint(
                        config,
                        my_team,
                        brain.assigned_lane,
                        my_pos,
                        &mut brain.lane_wp_idx,
                    );
                }
            } else {
                move_target = next_lane_waypoint(
                    config,
                    my_team,
                    brain.assigned_lane,
                    my_pos,
                    &mut brain.lane_wp_idx,
                );
            }
        }
        BotGoal::PushTurret => {
            if let Some(t_idx) = find_lane_enemy_turret(world, my_team, brain.assigned_lane, my_pos)
            {
                let t = &world.turrets[t_idx];
                if !is_turret_attackable_by_team(config, world, my_team, t) {
                    // Backdoor فعال شده یا سربازهای لاین مرده‌اند: سریع از برد تاور عقب بکش
                    let away = Vec3::new(my_pos.x - t.pos.x, 0.0, my_pos.z - t.pos.z)
                        .normalize_or_zero();
                    let t_range = config
                        .map
                        .turrets
                        .get(t.index)
                        .map(|td| td.attack_range)
                        .unwrap_or(24.0);
                    if horizontal_dist(my_pos, t.pos)
                        < t_range + config.bot_ai.tower_safety_margin + 2.0
                    {
                        move_target = Some(
                            t.pos + away * (t_range + config.bot_ai.tower_safety_margin + 5.0),
                        );
                    }
                } else {
                    let t_rad = config
                        .map
                        .turrets
                        .get(t.index)
                        .map(|td| td.base_radius.max(td.head_radius))
                        .unwrap_or(2.2);
                    let d = horizontal_dist(my_pos, t.pos);
                    let aim_pt = Vec3::new(t.pos.x, t.pos.y + t.height * 0.55, t.pos.z);
                    if d <= primary_range * 0.92
                        && is_structure_los_clear(physics_world, eye_origin, aim_pt, t_rad + 1.5)
                    {
                        if !handled_soul_orb {
                            desired_weapon = ActiveWeaponSlot::Primary;
                            aim_directive = Some(AimDirective {
                                pos: aim_pt,
                                is_enemy_hero: false,
                                hold_fire: false,
                                vertical_aim: false,
                                allow_grenade: false,
                            });
                        }
                        // اگر زیادی نزدیک تاور شدیم، کمی فاصله امن بگیر
                        if d < (primary_range * 0.55).max(t_rad + 4.0) {
                            let away = Vec3::new(my_pos.x - t.pos.x, 0.0, my_pos.z - t.pos.z)
                                .normalize_or_zero();
                            cmd.move_input = steer_bot_movement_dir(
                                config,
                                physics_world,
                                dynamic_walls,
                                slot_idx,
                                my_pos,
                                away,
                                None,
                            );
                        }
                    } else {
                        move_target = Some(t.pos);
                    }
                }
            } else {
                move_target = next_lane_waypoint(
                    config,
                    my_team,
                    brain.assigned_lane,
                    my_pos,
                    &mut brain.lane_wp_idx,
                );
            }
        }
        BotGoal::AttackAncient => {
            if let Some(anc) = world
                .ancients
                .iter()
                .find(|a| a.team != my_team && !a.is_dead && !a.is_invulnerable)
            {
                let d = horizontal_dist(my_pos, anc.pos);
                let aim_pt = Vec3::new(anc.pos.x, anc.pos.y + anc.height * 0.5, anc.pos.z);
                if d <= primary_range * 0.88 {
                    if !handled_soul_orb {
                        desired_weapon = ActiveWeaponSlot::Primary;
                        aim_directive = Some(AimDirective {
                            pos: aim_pt,
                            is_enemy_hero: false,
                            hold_fire: false,
                            vertical_aim: false,
                            allow_grenade: false,
                        });
                    }
                } else {
                    move_target = Some(anc.pos);
                }
            }
        }
        BotGoal::LaneFarm => {
            let (allied_frontline, lane_back_dir) =
                compute_allied_wave_tether(config, world, my_team, brain.assigned_lane, my_pos);
            let lane_forward_dir = -lane_back_dir;
            let creep_dir = evaluate_lane_creep_directive(
                config,
                world,
                me,
                primary_range * 1.02,
                profile,
            );
            let hp_ratio = (me.hero_hp / me.hero_max_hp.max(1.0)).clamp(0.0, 1.0);

            // ۱. اگر گوی زرد را هدف نگرفته‌ایم، اولویت هدف‌گیری لاین را مشخص کن:
            //    Last-Hit / Deny فوری -> هیل هم‌تیمی (اگر کلت درمانی داریم) -> آزار ایمن هیروی دشمن -> Hold-Fire روی سرباز -> ChipDown -> تاور
            if !handled_soul_orb {
                match creep_dir {
                    Some(LaneCreepDirective::KillNow {
                        pos,
                        is_deny: _,
                        use_pistol_override,
                    }) => {
                        if use_pistol_override {
                            desired_weapon = ActiveWeaponSlot::Pistol;
                            brain.pistol_tactical_hold_timer =
                                brain.pistol_tactical_hold_timer.max(0.30);
                        } else {
                            desired_weapon = ActiveWeaponSlot::Primary;
                        }
                        if is_shot_los_clear(physics_world, eye_origin, pos) {
                            let ready_weapon = !use_pistol_override
                                || me.active_weapon == ActiveWeaponSlot::Pistol;
                            aim_directive = Some(AimDirective {
                                pos,
                                is_enemy_hero: false,
                                hold_fire: !ready_weapon,
                                vertical_aim: false,
                                allow_grenade: false,
                            });
                        } else {
                            move_target = Some(pos);
                        }
                    }
                    other_creep_dir => {
                        // بررسی کلت درمانی روی هم‌تیمی زخمی در صورت نبود Last-Hit فوری
                        if let Some(ally_pos) = find_wounded_allied_hero_for_pistol_heal(
                            physics_world,
                            world,
                            slot_idx,
                            me,
                            eye_origin,
                        ) {
                            desired_weapon = ActiveWeaponSlot::Pistol;
                            brain.pistol_tactical_hold_timer =
                                brain.pistol_tactical_hold_timer.max(0.55);
                            aim_directive = Some(AimDirective {
                                pos: ally_pos,
                                is_enemy_hero: false,
                                hold_fire: me.active_weapon != ActiveWeaponSlot::Pistol,
                                vertical_aim: false,
                                allow_grenade: false,
                            });
                        } else {
                            // آزار ایمن هیروی دشمن (Safe Harass) فقط وقتی سربازی در آستانه HoldFire نباشد و جان خودمان خوب باشد
                            let holding_for_lasthit = matches!(
                                other_creep_dir,
                                Some(LaneCreepDirective::HoldFireTrack { .. })
                            );
                            let safe_harass_hero = if !holding_for_lasthit
                                && hp_ratio >= profile.retreat_hp_ratio + 0.16
                            {
                                find_best_visible_enemy_hero(
                                    world,
                                    slot_idx,
                                    my_team,
                                    my_pos,
                                    primary_range * 0.88,
                                )
                            } else {
                                None
                            };

                            if let Some((e_idx, enemy_pos)) = safe_harass_hero {
                                let dist = horizontal_dist(my_pos, enemy_pos);
                                if evaluate_pistol_combat_synergy(world, me, e_idx, dist, profile) {
                                    desired_weapon = ActiveWeaponSlot::Pistol;
                                    brain.pistol_tactical_hold_timer =
                                        brain.pistol_tactical_hold_timer.max(0.50);
                                }
                                let lead_pos = lead_target_pos(
                                    my_pos,
                                    enemy_pos,
                                    hero_velocities[e_idx],
                                    proj_speed,
                                    profile.aim_lead_factor,
                                );
                                if is_shot_los_clear(physics_world, eye_origin, lead_pos) {
                                    aim_directive = Some(AimDirective {
                                        pos: lead_pos,
                                        is_enemy_hero: true,
                                        hold_fire: false,
                                        vertical_aim: false,
                                        allow_grenade: false,
                                    });
                                } else {
                                    move_target = Some(enemy_pos);
                                }
                            } else if let Some(LaneCreepDirective::HoldFireTrack { pos, .. }) =
                                other_creep_dir
                            {
                                // دست نگه داشتن روی ماشه (Hold Fire) و تعقیب نشانه تا لحظه Last-Hit / Deny
                                desired_weapon = ActiveWeaponSlot::Primary;
                                if is_shot_los_clear(physics_world, eye_origin, pos) {
                                    aim_directive = Some(AimDirective {
                                        pos,
                                        is_enemy_hero: false,
                                        hold_fire: true,
                                        vertical_aim: false,
                                        allow_grenade: false,
                                    });
                                } else {
                                    move_target = Some(pos);
                                }
                            } else if let Some(LaneCreepDirective::ChipDown { pos, .. }) =
                                other_creep_dir
                            {
                                desired_weapon = ActiveWeaponSlot::Primary;
                                if is_shot_los_clear(physics_world, eye_origin, pos) {
                                    aim_directive = Some(AimDirective {
                                        pos,
                                        is_enemy_hero: false,
                                        hold_fire: false,
                                        vertical_aim: false,
                                        allow_grenade: false,
                                    });
                                } else {
                                    move_target = Some(pos);
                                }
                            } else if let Some(t_idx) = find_lane_enemy_turret(
                                world,
                                my_team,
                                brain.assigned_lane,
                                my_pos,
                            ) {
                                let t = &world.turrets[t_idx];
                                let t_rad = config
                                    .map
                                    .turrets
                                    .get(t.index)
                                    .map(|td| td.base_radius.max(td.head_radius))
                                    .unwrap_or(2.2);
                                let aim_pt =
                                    Vec3::new(t.pos.x, t.pos.y + t.height * 0.55, t.pos.z);
                                if is_turret_attackable_by_team(config, world, my_team, t)
                                    && horizontal_dist(my_pos, t.pos) <= primary_range * 0.92
                                    && is_structure_los_clear(
                                        physics_world,
                                        eye_origin,
                                        aim_pt,
                                        t_rad + 1.5,
                                    )
                                {
                                    aim_directive = Some(AimDirective {
                                        pos: aim_pt,
                                        is_enemy_hero: false,
                                        hold_fire: false,
                                        vertical_aim: false,
                                        allow_grenade: false,
                                    });
                                } else {
                                    move_target = next_lane_waypoint(
                                        config,
                                        my_team,
                                        brain.assigned_lane,
                                        my_pos,
                                        &mut brain.lane_wp_idx,
                                    );
                                }
                            } else {
                                move_target = next_lane_waypoint(
                                    config,
                                    my_team,
                                    brain.assigned_lane,
                                    my_pos,
                                    &mut brain.lane_wp_idx,
                                );
                            }
                        }
                    }
                }
            }

            // ۲. پوزیشن‌گیری هوشمند پشت موج سرباز خودی (Creep-Wave Tether) در حالت LaneFarm
            if move_target.is_none() {
                if let Some(target_pos) = aim_directive.map(|a| a.pos) {
                    let dist_to_target = horizontal_dist(my_pos, target_pos);
                    if let Some(front_pos) = allied_frontline {
                        // آیا ربات از خط مقدم سربازهای خودی جلوتر افتاده است؟
                        let ahead_of_wave = Vec3::new(
                            my_pos.x - front_pos.x,
                            0.0,
                            my_pos.z - front_pos.z,
                        )
                        .dot(lane_forward_dir);
                        if ahead_of_wave > -2.2 || dist_to_target < primary_range * 0.48 {
                            // عقب‌نشینی آرام به پشت خط مقدم سربازهای خودی
                            let safe_anchor = front_pos + lane_back_dir * 5.2;
                            let to_safe = Vec3::new(
                                safe_anchor.x - my_pos.x,
                                0.0,
                                safe_anchor.z - my_pos.z,
                            )
                            .normalize_or_zero();
                            if to_safe.length_squared() > 0.01 {
                                cmd.move_input = steer_bot_movement_dir(
                                    config,
                                    physics_world,
                                    dynamic_walls,
                                    slot_idx,
                                    my_pos,
                                    to_safe,
                                    None,
                                ) * 0.85;
                            }
                        } else if matches!(
                            creep_dir,
                            Some(LaneCreepDirective::HoldFireTrack { .. })
                        ) {
                            // حرکت جانبی ملایم حین انتظار برای Last-Hit تا هدف آسانی برای دشمن نباشد
                            brain.strafe_timer -= dt;
                            if brain.strafe_timer <= 0.0 {
                                brain.strafe_timer = 0.65 + brain.next_rand_f32() * 0.70;
                                brain.strafe_sign = -brain.strafe_sign;
                            }
                            let right = Vec3::new(-lane_forward_dir.z, 0.0, lane_forward_dir.x);
                            let safe_strafe = steer_bot_movement_dir(
                                config,
                                physics_world,
                                dynamic_walls,
                                slot_idx,
                                my_pos,
                                right * brain.strafe_sign,
                                None,
                            );
                            cmd.move_input =
                                (safe_strafe * (profile.strafe_intensity * 0.45)).clamp_length_max(0.55);
                        }
                    } else if dist_to_target < primary_range * 0.68 {
                        // هیچ سرباز خودی نزدیک نیست؛ به‌جای تانک کردن موج دشمن، با کایت کردن عقب بکش
                        cmd.move_input = steer_bot_movement_dir(
                            config,
                            physics_world,
                            dynamic_walls,
                            slot_idx,
                            my_pos,
                            lane_back_dir,
                            None,
                        ) * 0.85;
                    }
                }
            }
        }
    }

    // =========================================================================
    // اجرای تعویض سلاح هوشمند (بدون نوسان) و بررسی ریلود خودکار
    // =========================================================================
    if desired_weapon != me.active_weapon
        && brain.weapon_swap_lock_timer <= 0.0
        && !me.traversal.is_active
        && me.grenade_elapsed_and_duration.is_none()
    {
        cmd.switch_weapon_just_pressed = true;
        brain.weapon_swap_lock_timer = config.combat.weapon_swap_min_cooldown_secs.max(0.28);
    }

    // ریلود فقط زمانی که قصد تعویض سلاح در این تیک را نداریم
    if !cmd.switch_weapon_just_pressed {
        let mag_size = active_w.magazine_size.max(1) as f32;
        let ammo_ratio = (me.ammo_in_mag as f32) / mag_size;
        if me.reload_remaining.is_none() && ammo_ratio <= config.bot_ai.reload_ammo_ratio {
            cmd.reload_just_pressed = true;
        }
    }

    // =========================================================================
    // محاسبه حرکت با دور زدن موانع، کوه‌ها، دیوارها و بازیابی خودکار هنگام گیر افتادن
    // =========================================================================
    let wants_to_move = move_target.is_some();
    if let Some(dest) = move_target {
        let flat = Vec3::new(dest.x - my_pos.x, 0.0, dest.z - my_pos.z);
        if flat.length() > 0.75 {
            let desired_dir = flat.normalize_or_zero();
            let steered = if brain.unstuck_timer > 0.0 {
                brain.unstuck_timer -= dt;
                brain.unstuck_dir
            } else {
                steer_bot_movement_dir(
                    config,
                    physics_world,
                    dynamic_walls,
                    slot_idx,
                    my_pos,
                    desired_dir,
                    Some(Vec2::new(dest.x, dest.z)),
                )
            };
            let smooth_alpha = (10.0 * dt).clamp(0.08, 0.45);
            let next_smooth = if brain.smoothed_move_dir.length_squared() < 0.01 {
                steered
            } else {
                brain
                    .smoothed_move_dir
                    .lerp(steered, smooth_alpha)
                    .normalize_or_zero()
            };
            brain.smoothed_move_dir = next_smooth;
            cmd.move_input = next_smooth;
            if aim_directive.is_none() {
                cmd.aim_ray_dir = next_smooth;
                cmd.has_aim_ray = true;
            }
        }
    }

    // تشخیص گیر کردن (Stuck Recovery): اگر ربات قصد حرکت دارد ولی در ۰.۴۵ ثانیه کمتر از ۰.۳۵ متر جابه‌جا شده
    if wants_to_move && cmd.move_input.length_squared() > 0.04 {
        brain.stuck_check_timer -= dt;
        if brain.stuck_check_timer <= 0.0 {
            let moved_dist = horizontal_dist(my_pos, brain.last_checked_pos);
            brain.last_checked_pos = my_pos;
            brain.stuck_check_timer = 0.45;
            if moved_dist < 0.35 {
                brain.unstuck_side = -brain.unstuck_side;
                let base = cmd.move_input.normalize_or_zero();
                let escape = pick_clearest_escape_dir(
                    physics_world,
                    my_pos,
                    base,
                    brain.unstuck_side,
                );
                brain.unstuck_dir = escape;
                brain.unstuck_timer = 0.85;
                cmd.move_input = escape;
                // تلاش برای پرش/عبور از موانع کوتاه (سنگر/کیسه‌شن) در صورت گیر کردن
                cmd.space_just_pressed = true;
            }
        }
    } else {
        brain.last_checked_pos = my_pos;
        brain.stuck_check_timer = 0.45;
    }

    // =========================================================================
    // محاسبه نشانه‌گیری با خطای انسانی متناسب با درجه سختی، هدف‌گیری سه‌بعدی (برای گوی زرد) و شلیک / نارنجک
    // =========================================================================
    if let Some(aim) = aim_directive {
        let to_t = aim.pos - eye_origin;
        let dist = to_t.length();
        if dist > 0.1 {
            let base_dir = to_t / dist;
            // برای گوی زرد (که کوچک و شناور است) خطای نشانه کمی فشرده‌تر اعمال می‌شود
            let err_scale = if aim.vertical_aim { 0.55 } else { 1.0 };
            let jitter_rad = (profile.aim_error_deg * err_scale).to_radians();
            let yaw_err = brain.next_signed_f32() * jitter_rad;
            let pitch_err = brain.next_signed_f32() * jitter_rad * 0.35;
            let rot = Quat::from_euler(EulerRot::YXZ, yaw_err, pitch_err, 0.0);
            cmd.aim_ray_origin = eye_origin;
            cmd.aim_ray_dir = (rot * base_dir).normalize_or_zero();
            cmd.has_aim_ray = true;
            cmd.vertical_aim_held = aim.vertical_aim;

            if !aim.hold_fire
                && !cmd.switch_weapon_just_pressed
                && dist <= weapon_range * 0.98
                && me.reload_remaining.is_none()
            {
                cmd.fire_held = true;
                cmd.fire_just_pressed = world.tick % 4 == 0 || aim.vertical_aim;
            }

            if aim.is_enemy_hero
                && aim.allow_grenade
                && !aim.hold_fire
                && me.grenade_charges > 0
                && me.grenade_elapsed_and_duration.is_none()
                && dist >= 5.0
                && dist <= primary_range * 0.85
                && world.tick % 30 == (slot_idx as u64 % 30)
                && brain.next_rand_f32() < profile.grenade_use_chance
            {
                cmd.grenade_just_pressed = true;
            }
        }
    }

    cmd
}

/// دور زدن ترکیبی موانع: اول OBB موانع و دیوارهای داینامیک، سپس Raycast چندزاویه‌ای فیزیک روی کوه‌ها/دیوارها/تاورها
fn steer_bot_movement_dir(
    config: &GameConfig,
    physics_world: &CustomPhysicsWorld,
    dynamic_walls: &[(Vec2, Vec2, Quat, Quat, f32, f32)],
    slot_idx: usize,
    my_pos: Vec3,
    desired_dir: Vec3,
    goal_xz: Option<Vec2>,
) -> Vec3 {
    let flat_desired = Vec3::new(desired_dir.x, 0.0, desired_dir.z).normalize_or_zero();
    if flat_desired.length_squared() < 1e-5 {
        return Vec3::ZERO;
    }

    // ۱. دور زدن دقیق موانع سنگر/درخت/تکتونیک با الگوریتم اثبات‌شده بازی
    let obs_steered = steer_dir_around_obstacles(
        config,
        dynamic_walls,
        (slot_idx as u64) + 1000,
        my_pos,
        flat_desired,
        goal_xz,
        1.8,
        1.5,
        0.75,
    );
    let candidate = Vec3::new(obs_steered.x, 0.0, obs_steered.z).normalize_or_zero();
    if candidate.length_squared() < 1e-5 {
        return flat_desired;
    }

    // ۲. اسکن Raycast در ارتفاع سینه فقط برای دیوارهای عمودی (نادیده گرفتن رمپ، پله و کف لاین با normal.y >= 0.45)
    let query_groups = CollisionGroups::new(GROUP_SOLDIER, GROUP_WORLD);
    let probe_origin = my_pos + Vec3::Y * 1.15;
    let probe_dist = 2.4_f32;

    let is_wall_hit = |dir: Vec3| -> Option<f32> {
        let (_, rh) =
            physics_world.cast_ray(probe_origin, dir, probe_dist, query_groups, |_| true)?;
        if rh.normal.y.abs() >= 0.45 {
            // سطح قابل راه‌رفتن (رمپ / پله / کف زمین) دیوار نیست
            None
        } else {
            Some(rh.toi)
        }
    };

    if is_wall_hit(candidate).is_none() {
        return candidate;
    }

    // اگر دقیقاً دیوار عمودی جلو بود، نزدیک‌ترین زاویه باز را انتخاب کن
    let angles_deg = [30.0_f32, -30.0, 60.0, -60.0, 90.0, -90.0, 125.0, -125.0];
    let mut best_dir = candidate;
    let mut best_score = -10.0_f32;
    for &deg in &angles_deg {
        let test_dir = (Quat::from_rotation_y(deg.to_radians()) * candidate).normalize_or_zero();
        let clearance = is_wall_hit(test_dir).unwrap_or(probe_dist);
        let align = test_dir.dot(flat_desired);
        let score = clearance * 1.4 + align * 1.2;
        if score > best_score {
            best_score = score;
            best_dir = test_dir;
        }
    }
    best_dir
}

fn pick_clearest_escape_dir(
    physics_world: &CustomPhysicsWorld,
    my_pos: Vec3,
    blocked_dir: Vec3,
    preferred_side: f32,
) -> Vec3 {
    let query_groups = CollisionGroups::new(GROUP_SOLDIER, GROUP_WORLD);
    let origin = my_pos + Vec3::Y * 0.95;
    let base = if blocked_dir.length_squared() > 0.01 {
        blocked_dir.normalize()
    } else {
        Vec3::X
    };
    let s: f32 = if preferred_side >= 0.0 { 1.0 } else { -1.0 };
    let candidates: [f32; 6] = [
        75.0 * s,
        110.0 * s,
        -75.0 * s,
        -110.0 * s,
        150.0 * s,
        180.0,
    ];
    let mut best_dir =
        (Quat::from_rotation_y((90.0_f32 * s).to_radians()) * base).normalize_or_zero();
    let mut best_toi = -1.0_f32;
    for deg in candidates {
        let dir = (Quat::from_rotation_y(deg.to_radians()) * base).normalize_or_zero();
        let toi = match physics_world.cast_ray(origin, dir, 4.5, query_groups, |_| true) {
            None => 4.5,
            Some((_, rh)) => rh.toi,
        };
        if toi > best_toi {
            best_toi = toi;
            best_dir = dir;
        }
    }
    best_dir
}

fn is_structure_los_clear(
    physics_world: &CustomPhysicsWorld,
    eye_origin: Vec3,
    target_pos: Vec3,
    structure_pad: f32,
) -> bool {
    let to_t = target_pos - eye_origin;
    let dist = to_t.length();
    if dist <= structure_pad + 0.5 {
        return true;
    }
    let dir = to_t / dist;
    let query_groups = CollisionGroups::new(GROUP_SOLDIER, GROUP_WORLD);
    physics_world
        .cast_ray(
            eye_origin,
            dir,
            (dist - structure_pad).max(0.2),
            query_groups,
            |_| true,
        )
        .is_none()
}

fn is_shot_los_clear(
    physics_world: &CustomPhysicsWorld,
    eye_origin: Vec3,
    target_pos: Vec3,
) -> bool {
    let to_t = target_pos - eye_origin;
    let dist = to_t.length();
    if dist <= 1.2 {
        return true;
    }
    let dir = to_t / dist;
    let query_groups = CollisionGroups::new(GROUP_SOLDIER, GROUP_WORLD);
    physics_world
        .cast_ray(eye_origin, dir, (dist - 0.8).max(0.2), query_groups, |_| true)
        .is_none()
}

fn lead_target_pos(
    my_pos: Vec3,
    target_pos: Vec3,
    target_vel: Vec3,
    projectile_speed: f32,
    lead_factor: f32,
) -> Vec3 {
    if lead_factor <= 0.01 || projectile_speed <= 1.0 {
        return target_pos;
    }
    let dist = my_pos.distance(target_pos);
    let travel_time = (dist / projectile_speed).min(0.85);
    let flat_vel = Vec3::new(target_vel.x, 0.0, target_vel.z);
    target_pos + flat_vel * (travel_time * lead_factor)
}

fn horizontal_dist(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

fn find_best_visible_enemy_hero(
    world: &AuthoritativeWorldState,
    slot_idx: usize,
    my_team: TeamId,
    my_pos: Vec3,
    max_dist: f32,
) -> Option<(usize, Vec3)> {
    let mut best: Option<(usize, Vec3, f32)> = None;
    for (idx, p) in world.players.iter().enumerate() {
        if idx == slot_idx || p.is_dead || p.hero_team == my_team || p.hero_team == TeamId::Neutral
        {
            continue;
        }
        if !world.is_slot_los_visible_to_team(my_team, idx) {
            continue;
        }
        let d = horizontal_dist(my_pos, p.soldier_pos);
        if d <= max_dist && best.map_or(true, |(_, _, bd)| d < bd) {
            best = Some((idx, p.soldier_pos + Vec3::Y * 1.0, d));
        }
    }
    best.map(|(i, p, _)| (i, p))
}

fn find_best_visible_enemy_creep(
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    my_pos: Vec3,
    max_dist: f32,
    last_hit_skill: f32,
    weapon_damage: f32,
) -> Option<Vec3> {
    let mut best: Option<(Vec3, f32)> = None;
    for c in &world.creeps {
        if c.is_dead || c.team == my_team || c.team == TeamId::Neutral {
            continue;
        }
        if !world.is_creep_los_visible_to_team(my_team, c.id) {
            continue;
        }
        let d = horizontal_dist(my_pos, c.pos);
        if d > max_dist {
            continue;
        }
        let hp_bonus = if c.hp <= weapon_damage * 1.35 {
            -40.0 * last_hit_skill
        } else {
            (c.hp / c.max_hp.max(1.0)) * 8.0
        };
        let score = d + hp_bonus;
        if best.map_or(true, |(_, bs)| score < bs) {
            best = Some((c.pos + Vec3::Y * 0.85, score));
        }
    }
    best.map(|(p, _)| p)
}

fn find_lane_enemy_turret(
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    lane: LaneId,
    my_pos: Vec3,
) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (idx, t) in world.turrets.iter().enumerate() {
        if t.is_dead || t.is_invulnerable || t.team == my_team || t.lane != lane {
            continue;
        }
        let d = horizontal_dist(my_pos, t.pos);
        if best.map_or(true, |(_, bd)| d < bd) {
            best = Some((idx, d));
        }
    }
    best.map(|(i, _)| i)
}

fn has_allied_lane_creeps_near(
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    center: Vec3,
    radius: f32,
) -> bool {
    world.creeps.iter().any(|c| {
        !c.is_dead
            && c.camp_index.is_none()
            && c.team == my_team
            && horizontal_dist(c.pos, center) <= radius
    })
}

/// بررسی دقیق قوانین Backdoor تاور: تاور فقط زمانی قابل حمله است که invulnerable نباشد و سرباز لاین خودی داخل شعاع Backdoor باشد
fn is_turret_attackable_by_team(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    t: &crate::TurretState,
) -> bool {
    if t.is_dead || t.is_invulnerable || t.team == my_team {
        return false;
    }
    let requires_creeps = config
        .map
        .turrets
        .get(t.index)
        .map(|td| td.backdoor_protection_requires_creeps)
        .unwrap_or(true);
    if !requires_creeps {
        return true;
    }
    let backdoor_r = config.combat.turret_backdoor_creep_radius;
    has_allied_lane_creeps_near(world, my_team, t.pos, backdoor_r)
}

fn enemy_turret_danger_escape_dir(
    config: &GameConfig,
    world: &AuthoritativeWorldState,
    my_team: TeamId,
    my_pos: Vec3,
) -> Option<Vec3> {
    let margin = config.bot_ai.tower_safety_margin;
    for t in &world.turrets {
        if t.is_dead || t.team == my_team {
            continue;
        }
        let t_range = config
            .map
            .turrets
            .get(t.index)
            .map(|td| td.attack_range)
            .unwrap_or(24.0);
        let d = horizontal_dist(my_pos, t.pos);
        // اگر داخل برد تاور هستیم و یا Backdoor فعال است یا سرباز لاین خودی داخل برد تاور نیست، فوراً عقب بکش
        let creeps_tanking = has_allied_lane_creeps_near(world, my_team, t.pos, t_range + 1.5);
        let attackable = is_turret_attackable_by_team(config, world, my_team, t);
        if d < t_range + margin && (!creeps_tanking || !attackable) {
            let away = Vec3::new(my_pos.x - t.pos.x, 0.0, my_pos.z - t.pos.z).normalize_or_zero();
            if away.length_squared() > 0.01 {
                return Some(away);
            }
        }
    }
    None
}

fn ordered_lane_waypoints(config: &GameConfig, my_team: TeamId, lane: LaneId) -> Option<Vec<Vec3>> {
    let lane_def = config.map.lanes.iter().find(|l| l.lane == lane)?;
    if lane_def.waypoints.is_empty() {
        return None;
    }
    let ordered: Vec<Vec3> = match my_team {
        TeamId::Dawn => lane_def
            .waypoints
            .iter()
            .map(|&(x, y, z)| Vec3::new(x, y, z))
            .collect(),
        TeamId::Dusk => lane_def
            .waypoints
            .iter()
            .rev()
            .map(|&(x, y, z)| Vec3::new(x, y, z))
            .collect(),
        TeamId::Neutral => return None,
    };
    Some(ordered)
}

/// یافتن نزدیک‌ترین سگمنت روی خط لاین (بین دو waypoint متوالی) برای پیشروی یکنواخت بدون عقب‌گرد
fn nearest_lane_segment_index(ordered: &[Vec3], my_pos: Vec3) -> usize {
    if ordered.len() <= 1 {
        return 0;
    }
    let p = Vec2::new(my_pos.x, my_pos.z);
    let mut best_seg = 0usize;
    let mut best_d2 = f32::MAX;
    for i in 0..(ordered.len() - 1) {
        let a = Vec2::new(ordered[i].x, ordered[i].z);
        let b = Vec2::new(ordered[i + 1].x, ordered[i + 1].z);
        let ab = b - a;
        let len2 = ab.length_squared();
        let t = if len2 > 1e-5 {
            ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let proj = a + ab * t;
        let d2 = p.distance_squared(proj);
        if d2 < best_d2 {
            best_d2 = d2;
            best_seg = i;
        }
    }
    best_seg
}

fn next_lane_waypoint(
    config: &GameConfig,
    my_team: TeamId,
    lane: LaneId,
    my_pos: Vec3,
    lane_wp_idx: &mut usize,
) -> Option<Vec3> {
    let ordered = ordered_lane_waypoints(config, my_team, lane)?;
    let last_idx = ordered.len().saturating_sub(1);
    let reach_r = config.bot_ai.waypoint_reach_radius;

    // اگر ربات هنوز نزدیک waypoint فعلی شده، یکنواخت به waypoint بعدی جلو برو (هرگز عقب برنگرد!)
    let mut idx = (*lane_wp_idx).min(last_idx);
    let seg = nearest_lane_segment_index(&ordered, my_pos);
    let seg_next = (seg + 1).min(last_idx);
    if seg_next > idx {
        idx = seg_next;
    }
    while idx < last_idx && horizontal_dist(my_pos, ordered[idx]) <= reach_r {
        idx += 1;
    }
    *lane_wp_idx = idx;
    Some(ordered[idx])
}

fn next_retreat_waypoint(
    config: &GameConfig,
    my_team: TeamId,
    lane: LaneId,
    my_pos: Vec3,
    lane_wp_idx: &mut usize,
) -> Option<Vec3> {
    let fountain = team_fountain_pos(config, my_team)?;
    if horizontal_dist(my_pos, fountain) <= 3.5 {
        *lane_wp_idx = 0;
        return None;
    }
    let Some(ordered) = ordered_lane_waypoints(config, my_team, lane) else {
        return Some(fountain);
    };
    let reach_r = config.bot_ai.waypoint_reach_radius;
    let seg = nearest_lane_segment_index(&ordered, my_pos);
    let mut idx = (*lane_wp_idx).min(seg);
    while idx > 0 && horizontal_dist(my_pos, ordered[idx]) <= reach_r {
        idx -= 1;
    }
    *lane_wp_idx = idx;
    if idx == 0
        && (horizontal_dist(my_pos, ordered[0]) <= reach_r
            || horizontal_dist(my_pos, fountain) < horizontal_dist(ordered[0], fountain))
    {
        return Some(fountain);
    }
    Some(ordered[idx])
}