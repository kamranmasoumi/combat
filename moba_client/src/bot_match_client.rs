use crate::backend_client::ActiveMatchInfo;
use crate::pregame_ui::{AppScreenState, PendingMatchConnection};
use bevy::app::{AppExit, ScheduleRunnerPlugin};
use bevy::prelude::*;
use moba_shared::{
    create_shared_renet_server, step_bot_ai_system, step_couriers_system,
    step_shadow_blade_system, step_teleports_system, step_weather_and_environment_system,
    try_activate_item_ability, try_activate_shadow_blade, try_buy_cart, try_buy_item,
    try_buy_recipe, try_cancel_teleport, try_courier_deliver, try_courier_move_to,
    try_courier_return_to_fountain, try_cycle_item_mode, try_move_courier_item_to_stash,
    try_move_hero_item_to_stash, try_move_stash_item_to_courier, try_move_stash_item_to_hero,
    try_pickup_simorgh_feather, try_sell_courier_item, try_sell_item, try_sell_stash_item,
    try_start_teleport, try_swap_courier_slots, try_swap_inventory_slots,
    try_swap_stash_slots, try_take_all_stash_to_hero, try_transfer_courier_item_to_hero,
    try_transfer_hero_item_to_courier, AuthoritativeMatchState, AuthoritativeWorldState,
    BotAiRuntime, BotDifficulty, ClientInputCommand, ClientLobbyMessage, CustomPhysicsWorld,
    GameConfig, GameplayFxEvent, ItemsConfig, LobbyPlayerInfo, MatchPhase, MobaPhysicsSet,
    MobaSharedPhysicsPlugin, PhysicsRole, PhysicsSoldier, ServerLobbyPacket, ServerMatchMessage,
    TeamId, CHANNEL_RELIABLE_FX, CHANNEL_RELIABLE_LOBBY, CHANNEL_UNRELIABLE_STATE,
};
use renet::{ClientId, RenetServer, ServerEvent};
use renet_netcode::NetcodeServerTransport;
use std::collections::HashSet;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

// =============================================================================
// سرور لوکال بازی با ربات‌ها (قوانین واقعی مچ + هوش مصنوعی سه‌لایه در moba_shared)
// =============================================================================

#[derive(Clone, Debug)]
pub struct BotMatchLaunchRequest {
    pub hero_id: String,
    pub player_team: TeamId,
    pub difficulty: BotDifficulty,
    pub team_size: usize,
}

#[derive(Resource, Default)]
pub struct PendingBotMatchLaunch(pub Option<BotMatchLaunchRequest>);

pub struct EmbeddedBotServerHandle {
    pub addr: String,
    pub port: u16,
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

impl EmbeddedBotServerHandle {
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(jh) = self.join_handle.take() {
            let _ = jh.join();
        }
    }
}

impl Drop for EmbeddedBotServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Resource)]
#[allow(dead_code)]
pub struct ActiveBotMatchSession {
    pub handle: Option<EmbeddedBotServerHandle>,
    pub is_active: bool,
    pub difficulty: BotDifficulty,
    pub team_size: usize,
}

impl Default for ActiveBotMatchSession {
    fn default() -> Self {
        Self {
            handle: None,
            is_active: false,
            difficulty: BotDifficulty::Medium,
            team_size: 5,
        }
    }
}

#[derive(Resource)]
struct BotServerNetwork {
    server: RenetServer,
    transport: NetcodeServerTransport,
}

#[derive(Resource)]
struct BotServerStopFlag(Arc<AtomicBool>);

#[derive(Resource)]
struct BotClientSyncConfig(GameConfig);

#[derive(Resource, Default)]
struct BotServerRuntime {
    initialized: bool,
    owner_client_id: Option<ClientId>,
    paused: bool,
    serialize_buf: Vec<u8>,
}

fn bot_server_not_paused(rt: Res<BotServerRuntime>) -> bool {
    !rt.paused
}

fn spawn_embedded_bot_server(
    mut config: GameConfig,
    items_config: ItemsConfig,
    req: BotMatchLaunchRequest,
) -> EmbeddedBotServerHandle {
    let client_sync_config = config.clone();
    let port = UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .map(|a| a.port())
        .expect("خطای بحرانی: پورت آزاد UDP روی 127.0.0.1 برای Bot Match یافت نشد");
    let addr = format!("127.0.0.1:{}", port);
    config.network.server_bind_addr = addr.clone();
    config.network.server_public_addr = addr.clone();
    config.network.max_clients = 2;

    let stop_flag = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop_flag);

    let join_handle = thread::spawn(move || {
        run_embedded_bot_server_loop(config, client_sync_config, items_config, req, thread_stop);
    });

    thread::sleep(Duration::from_millis(60));

    EmbeddedBotServerHandle {
        addr,
        port,
        stop_flag,
        join_handle: Some(join_handle),
    }
}

fn run_embedded_bot_server_loop(
    config: GameConfig,
    client_sync_config: GameConfig,
    items_config: ItemsConfig,
    req: BotMatchLaunchRequest,
    stop_flag: Arc<AtomicBool>,
) {
    let tick_hz = config.network.server_tick_rate_hz;
    let substeps = config.physics.substeps;
    let (server, transport) = create_shared_renet_server(&config.network);
    let world_state = AuthoritativeWorldState::new_from_config(&config);

    let team_size = req.team_size.clamp(1, 5);
    let total_slots = team_size * 2;

    let player_hero_id = if config.heroes.iter().any(|h| h.id == req.hero_id) {
        req.hero_id.clone()
    } else {
        config.heroes[0].id.clone()
    };

    // انتخاب هیروهای غیرتکراری برای ربات‌ها
    let mut available_heroes: Vec<String> = config
        .heroes
        .iter()
        .filter(|h| h.id != player_hero_id)
        .map(|h| h.id.clone())
        .collect();
    if available_heroes.is_empty() {
        available_heroes.push(player_hero_id.clone());
    }

    let player_team = match req.player_team {
        TeamId::Dusk => TeamId::Dusk,
        _ => TeamId::Dawn,
    };
    let enemy_team = match player_team {
        TeamId::Dawn => TeamId::Dusk,
        _ => TeamId::Dawn,
    };

    let mut match_state = AuthoritativeMatchState::new(total_slots);
    match_state.phase = MatchPhase::InGame;
    match_state.players.clear();

    // اسلات ۰: بازیکن انسانی
    match_state.players.push(LobbyPlayerInfo {
        slot_index: 0,
        client_id: None,
        user_id: Some("player_local".to_string()),
        team: player_team,
        connected: false,
        selected_hero_id: Some(player_hero_id),
        map_loaded: true,
    });

    // اسلات‌های ۱ تا team_size-1: هم‌تیمی‌های ربات
    // اسلات‌های team_size تا 2*team_size-1: ربات‌های تیم حریف
    for slot_idx in 1..total_slots {
        let team = if slot_idx < team_size {
            player_team
        } else {
            enemy_team
        };
        let hero_id = available_heroes[(slot_idx - 1) % available_heroes.len()].clone();
        match_state.players.push(LobbyPlayerInfo {
            slot_index: slot_idx,
            client_id: None,
            user_id: Some(format!("bot_{}_{}", req.difficulty.as_str().to_lowercase(), slot_idx)),
            team,
            connected: true,
            selected_hero_id: Some(hero_id),
            map_loaded: true,
        });
    }
    match_state.dirty = true;

    let mut human_slots = HashSet::new();
    human_slots.insert(0usize);
    let bot_ai_runtime = BotAiRuntime::new_for_match(req.difficulty, human_slots);

    App::new()
        .add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(
            Duration::from_secs_f64(1.0 / tick_hz),
        )))
        .add_plugins(MobaSharedPhysicsPlugin {
            role: PhysicsRole::Server,
            tick_rate_hz: tick_hz,
            substeps,
        })
        .insert_resource(config)
        .insert_resource(BotClientSyncConfig(client_sync_config))
        .insert_resource(items_config)
        .insert_resource(world_state)
        .insert_resource(match_state)
        .insert_resource(bot_ai_runtime)
        .insert_resource(BotServerNetwork { server, transport })
        .insert_resource(BotServerStopFlag(stop_flag))
        .init_resource::<BotServerRuntime>()
        .configure_sets(
            FixedUpdate,
            (
                MobaPhysicsSet::Drive,
                MobaPhysicsSet::Simulate,
                MobaPhysicsSet::React,
            )
                .run_if(bot_server_not_paused),
        )
        .add_systems(
            FixedUpdate,
            (
                bot_server_init_and_receive_system.before(MobaPhysicsSet::Drive),
                step_bot_ai_system
                    .before(MobaPhysicsSet::Drive)
                    .run_if(bot_server_not_paused),
                step_couriers_system
                    .after(MobaPhysicsSet::Drive)
                    .before(bot_server_send_snapshot_system)
                    .run_if(bot_server_not_paused),
                step_teleports_system
                    .after(MobaPhysicsSet::Drive)
                    .before(bot_server_send_snapshot_system)
                    .run_if(bot_server_not_paused),
                step_shadow_blade_system
                    .after(MobaPhysicsSet::Drive)
                    .before(bot_server_send_snapshot_system)
                    .run_if(bot_server_not_paused),
                step_weather_and_environment_system
                    .after(MobaPhysicsSet::Drive)
                    .before(bot_server_send_snapshot_system)
                    .run_if(bot_server_not_paused),
                bot_server_send_snapshot_system.after(MobaPhysicsSet::React),
            ),
        )
        .run();
}

#[allow(clippy::too_many_arguments)]
fn bot_server_init_and_receive_system(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    config: Res<GameConfig>,
    client_sync_config: Res<BotClientSyncConfig>,
    items_config: Res<ItemsConfig>,
    physics_world: Res<CustomPhysicsWorld>,
    stop_flag: Res<BotServerStopFlag>,
    mut app_exit: MessageWriter<AppExit>,
    mut net: ResMut<BotServerNetwork>,
    mut match_state: ResMut<AuthoritativeMatchState>,
    mut world: ResMut<AuthoritativeWorldState>,
    mut rt: ResMut<BotServerRuntime>,
    existing_soldiers: Query<(Entity, &PhysicsSoldier)>,
) {
    if stop_flag.0.load(Ordering::SeqCst) {
        app_exit.write(AppExit::Success);
        return;
    }

    if !rt.initialized {
        rt.initialized = true;
        let old_ents: Vec<Entity> = existing_soldiers.iter().map(|(e, _)| e).collect();
        world.init_multiplayer_players(&config, &match_state, &mut commands, &old_ents);
        for slot_idx in 1..world.players.len() {
            world.players[slot_idx].is_disconnected = false;
        }
    }

    let net_inner = &mut *net;
    net_inner.server.update(time.delta());
    let _ = net_inner.transport.update(time.delta(), &mut net_inner.server);

    while let Some(event) = net_inner.server.get_event() {
        match event {
            ServerEvent::ClientConnected { client_id } => {
                rt.owner_client_id = Some(client_id);
                if let Some(p0) = match_state.players.get_mut(0) {
                    p0.client_id = Some(client_id);
                    p0.connected = true;
                    p0.map_loaded = true;
                }
                match_state.dirty = true;
                world.set_slot_connected(0, true, &config);

                let sync_pkt = ServerLobbyPacket::SyncConfigs {
                    game_config: client_sync_config.0.clone(),
                    items_config: items_config.clone(),
                };
                if let Ok(bytes) = bincode::serialize(&sync_pkt) {
                    net_inner
                        .server
                        .send_message(client_id, CHANNEL_RELIABLE_LOBBY, bytes);
                }
                let msg = ServerLobbyPacket::MatchState(ServerMatchMessage {
                    your_slot: 0,
                    state: match_state.snapshot(),
                });
                if let Ok(bytes) = bincode::serialize(&msg) {
                    net_inner
                        .server
                        .send_message(client_id, CHANNEL_RELIABLE_LOBBY, bytes);
                }
            }
            ServerEvent::ClientDisconnected { client_id, .. } => {
                if rt.owner_client_id == Some(client_id) {
                    rt.owner_client_id = None;
                    stop_flag.0.store(true, Ordering::SeqCst);
                    app_exit.write(AppExit::Success);
                    return;
                }
            }
        }
    }

    let Some(client_id) = rt.owner_client_id else {
        return;
    };

    while let Some(bytes) = net_inner
        .server
        .receive_message(client_id, CHANNEL_RELIABLE_LOBBY)
    {
        if let Ok(msg) = bincode::deserialize::<ClientLobbyMessage>(&bytes) {
            match msg {
                ClientLobbyMessage::TogglePause => {
                    rt.paused = !rt.paused;
                }
                ClientLobbyMessage::BuyItem { item_id } => {
                    try_buy_item(&mut world, 0, &item_id, &config, &items_config);
                }
                ClientLobbyMessage::BuyRecipe { item_id } => {
                    try_buy_recipe(&mut world, 0, &item_id, &config, &items_config);
                }
                ClientLobbyMessage::BuyCart { item_ids } => {
                    try_buy_cart(&mut world, 0, &item_ids, &config, &items_config);
                }
                ClientLobbyMessage::SellItem { inv_index } => {
                    try_sell_item(&mut world, 0, inv_index, &config, &items_config);
                }
                ClientLobbyMessage::CycleItemMode { inv_index } => {
                    try_cycle_item_mode(&mut world, 0, inv_index, &config, &items_config);
                }
                ClientLobbyMessage::SwapInventorySlots { from_slot, to_slot } => {
                    try_swap_inventory_slots(&mut world, 0, from_slot, to_slot, &items_config);
                }
                ClientLobbyMessage::SwapCourierSlots { from_slot, to_slot } => {
                    try_swap_courier_slots(&mut world, 0, from_slot, to_slot, &config);
                }
                ClientLobbyMessage::SwapStashSlots { from_slot, to_slot } => {
                    try_swap_stash_slots(&mut world, 0, from_slot, to_slot, &items_config);
                }
                ClientLobbyMessage::SellCourierItem { inv_index } => {
                    try_sell_courier_item(&mut world, 0, inv_index, &config, &items_config);
                }
                ClientLobbyMessage::CourierDeliver => {
                    try_courier_deliver(&mut world, 0, &config, &items_config);
                }
                ClientLobbyMessage::CourierReturnToFountain => {
                    try_courier_return_to_fountain(&mut world, 0);
                }
                ClientLobbyMessage::CourierMoveTo { world_pos } => {
                    try_courier_move_to(&mut world, 0, world_pos, &config);
                }
                ClientLobbyMessage::TransferHeroItemToCourier { hero_slot } => {
                    try_transfer_hero_item_to_courier(
                        &mut world,
                        0,
                        hero_slot,
                        &config,
                        &items_config,
                    );
                }
                ClientLobbyMessage::TransferCourierItemToHero { courier_slot } => {
                    try_transfer_courier_item_to_hero(
                        &mut world,
                        0,
                        courier_slot,
                        &config,
                        &items_config,
                    );
                }
                ClientLobbyMessage::MoveHeroItemToStash { hero_slot } => {
                    try_move_hero_item_to_stash(&mut world, 0, hero_slot, &config, &items_config);
                }
                ClientLobbyMessage::MoveStashItemToHero { stash_slot } => {
                    try_move_stash_item_to_hero(&mut world, 0, stash_slot, &config, &items_config);
                }
                ClientLobbyMessage::MoveCourierItemToStash { courier_slot } => {
                    try_move_courier_item_to_stash(
                        &mut world,
                        0,
                        courier_slot,
                        &config,
                        &items_config,
                    );
                }
                ClientLobbyMessage::MoveStashItemToCourier { stash_slot } => {
                    try_move_stash_item_to_courier(
                        &mut world,
                        0,
                        stash_slot,
                        &config,
                        &items_config,
                    );
                }
                ClientLobbyMessage::SellStashItem { stash_slot } => {
                    try_sell_stash_item(&mut world, 0, stash_slot, &items_config);
                }
                ClientLobbyMessage::TakeAllStashToHero => {
                    try_take_all_stash_to_hero(&mut world, 0, &config, &items_config);
                }
                ClientLobbyMessage::StartTeleport {
                    inv_index,
                    target_pos,
                    from_minimap,
                } => {
                    try_start_teleport(
                        &mut world,
                        0,
                        inv_index,
                        target_pos,
                        from_minimap,
                        &config,
                        &items_config,
                        &physics_world,
                    );
                }
                ClientLobbyMessage::CancelTeleport => {
                    try_cancel_teleport(&mut world, 0);
                }
                ClientLobbyMessage::ActivateShadowBlade { inv_index } => {
                    try_activate_shadow_blade(&mut world, 0, inv_index, &items_config);
                }
                ClientLobbyMessage::ActivateItem { inv_index } => {
                    try_activate_item_ability(&mut world, 0, inv_index, &config, &items_config);
                }
                ClientLobbyMessage::PickupSimorghFeather { drop_id } => {
                    try_pickup_simorgh_feather(&mut world, 0, drop_id, &config, &items_config);
                }
                _ => {}
            }
        }
    }

    while let Some(bytes) = net_inner
        .server
        .receive_message(client_id, CHANNEL_UNRELIABLE_STATE)
    {
        if let Ok(cmd) = bincode::deserialize::<ClientInputCommand>(&bytes) {
            if !rt.paused {
                world.set_slot_input(0, cmd);
            }
        }
    }
}

fn bot_server_send_snapshot_system(
    config: Res<GameConfig>,
    items_config: Res<ItemsConfig>,
    mut net: ResMut<BotServerNetwork>,
    mut match_state: ResMut<AuthoritativeMatchState>,
    mut world: ResMut<AuthoritativeWorldState>,
    mut rt: ResMut<BotServerRuntime>,
) {
    let Some(cid) = rt.owner_client_id else {
        return;
    };

    if match_state.dirty {
        let msg = ServerLobbyPacket::MatchState(ServerMatchMessage {
            your_slot: 0,
            state: match_state.snapshot(),
        });
        rt.serialize_buf.clear();
        if bincode::serialize_into(&mut rt.serialize_buf, &msg).is_ok() {
            net.server
                .send_message(cid, CHANNEL_RELIABLE_LOBBY, rt.serialize_buf.clone());
        }
        match_state.dirty = false;
    }

    world.advance_snapshot_tick();
    let snap = world.build_snapshot_for_slot(&config, &items_config, 0);
    rt.serialize_buf.clear();
    if bincode::serialize_into(&mut rt.serialize_buf, &snap).is_ok() {
        net.server
            .send_message(cid, CHANNEL_UNRELIABLE_STATE, rt.serialize_buf.clone());
    }

    if !world.pending_fx.is_empty() || !world.pending_private_fx.is_empty() {
        let fx_batch: Vec<GameplayFxEvent> = world.pending_fx.drain(..).collect();
        let private_fx_batch: Vec<(usize, GameplayFxEvent)> =
            world.pending_private_fx.drain(..).collect();
        let mut filtered_fx = world.filter_fx_for_slot(&config, 0, &fx_batch);
        for (target_slot, ev) in private_fx_batch {
            if target_slot == 0 {
                filtered_fx.push(ev);
            }
        }
        if !filtered_fx.is_empty() {
            rt.serialize_buf.clear();
            if bincode::serialize_into(&mut rt.serialize_buf, &filtered_fx).is_ok() {
                net.server
                    .send_message(cid, CHANNEL_RELIABLE_FX, rt.serialize_buf.clone());
            }
        }
    }

    let net_inner = &mut *net;
    net_inner.transport.send_packets(&mut net_inner.server);
}

pub struct BotMatchClientPlugin;

impl Plugin for BotMatchClientPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingBotMatchLaunch>()
            .init_resource::<ActiveBotMatchSession>()
            .add_systems(
                Update,
                launch_embedded_bot_match_system.run_if(in_state(AppScreenState::PreGame)),
            )
            .add_systems(
                OnExit(AppScreenState::InGame),
                cleanup_bot_match_session_system,
            );
    }
}

fn launch_embedded_bot_match_system(
    config: Res<GameConfig>,
    items_cfg: Res<ItemsConfig>,
    mut pending_bot: ResMut<PendingBotMatchLaunch>,
    mut pending_conn: ResMut<PendingMatchConnection>,
    mut session: ResMut<ActiveBotMatchSession>,
    mut next_screen: ResMut<NextState<AppScreenState>>,
) {
    let Some(req) = pending_bot.0.take() else {
        return;
    };

    if let Some(mut old) = session.handle.take() {
        old.stop();
    }

    let team_size = req.team_size.clamp(1, 5);
    let team_id = match req.player_team {
        TeamId::Dusk => 2,
        _ => 1,
    };
    let difficulty = req.difficulty;
    let handle = spawn_embedded_bot_server(config.clone(), items_cfg.clone(), req);
    let addr = handle.addr.clone();
    let port = handle.port;

    *session = ActiveBotMatchSession {
        handle: Some(handle),
        is_active: true,
        difficulty,
        team_size,
    };

    pending_conn.0 = Some(ActiveMatchInfo {
        room_id: format!("bot_match_{}", difficulty.as_str().to_lowercase()),
        port,
        server_addr: addr,
        ticket_id: "BOT_MATCH_LOCAL".to_string(),
        player_count: (team_size * 2) as _,
        team_id,
        slot_index: 0,
        participant_status: "connected".to_string(),
        game_link: String::new(),
        is_spectator: false,
    });

    next_screen.set(AppScreenState::InGame);
}

fn cleanup_bot_match_session_system(
    mut session: ResMut<ActiveBotMatchSession>,
    mut pending_bot: ResMut<PendingBotMatchLaunch>,
) {
    if let Some(mut h) = session.handle.take() {
        h.stop();
    }
    *session = ActiveBotMatchSession::default();
    pending_bot.0 = None;
}