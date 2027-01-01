use std::ops::Index;

// This module details how the Renet Server and Renet Client are to operate. It does not bother with how the main menu establishes initial connections between the players.
// sd = SingleDevice, hp = Hostplayer, cl = client.
use bevy::{color::palettes::tailwind::SLATE_700, prelude::*};
#[cfg(not(feature = "steam"))]
use bevy_renet::netcode::{NetcodeClientPlugin, NetcodeServerPlugin};
use bevy_renet::{
    RenetClient, RenetClientPlugin, RenetServer, RenetServerEvent, RenetServerPlugin,
    renet::DefaultChannel,
};
use core_game_logic::{
    players::{ActivePlayer, PlayerDirectory, PlayerId},
    requests::{BackendRequest, RequestType, kick_player, try_consume_request},
    tiles::TileType,
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState, OperatingPlayer, VERSION_NUMBER,
    functional_assets::{LOGICAL_MARKETS, LogicalWorld, MAX_VISUAL_PLAYERS, create_board},
    inputs_interface::{ActionInputManager, RequestLog},
    main_menu::PresetBoardSizes,
    vis_effect_reactions::UserBannerMessage,
};

pub struct MultiplayerPlugin;

impl Plugin for MultiplayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((RenetClientPlugin, RenetServerPlugin));

        #[cfg(feature = "steam")]
        {
            use bevy_renet::steam::{
                SteamClientPlugin, SteamErrorEvent, SteamServerPlugin, SteamServerTransport,
            };

            app.add_plugins((SteamServerPlugin, SteamClientPlugin));

            let client = bevy_renet::steam::steamworks::Client::init_app(STEAM_APP_ID).unwrap();
            client.networking_utils().init_relay_network_access();

            app.insert_non_send(client);

            fn steam_callbacks(client: NonSend<bevy_renet::steam::steamworks::Client>) {
                client.run_callbacks();
            }

            app.add_systems(PreUpdate, steam_callbacks);

            app.add_observer(|err: On<SteamErrorEvent>| error!("{:?}", err));

            app.add_systems(OnEnter(crate::AppState::MainMenu), |world: &mut World| {
                use bevy_renet::steam::SteamClientTransport;

                world.remove_non_send::<SteamServerTransport>();
                world.remove_resource::<SteamClientTransport>();
                world.remove_resource::<RenetClient>();
                world.remove_resource::<RenetServer>();
                world.remove_resource::<LivingPlayersWhoHaveDisconnectedSinceLastAction>();
            });

            #[cfg(debug_assertions)]
            app.add_systems(
                Update,
                (|client: Res<RenetClient>,
                  mut frames: Local<u16>| {
                    *frames += 1;
                    if *frames < 180 {
                        return;
                    }
                    *frames = 0;
                    info!("CLIENT STATUS connecting: {} connected: {}, disconnected: {}, disconnect reason: {:?}", client.is_connecting(), client.is_connected(), client.is_disconnected(), client.disconnect_reason())
                })
                .run_if(resource_exists::<RenetClient>),
            );

            #[cfg(debug_assertions)]
            app.add_systems(
                Update,
                |client: NonSend<bevy_renet::steam::steamworks::Client>, mut frames: Local<u16>| {
                    *frames += 1;
                    if *frames < 180 {
                        return;
                    }
                    *frames = 0;
                    info!("STEAM USER ID: {:?}", client.user().steam_id());
                    info!(
                        "STEAM NETWORKING: {:?}",
                        client.networking_utils().detailed_relay_network_status()
                    )
                },
            );
        }

        #[cfg(not(feature = "steam"))]
        app.add_plugins((NetcodeClientPlugin, NetcodeServerPlugin));
        #[cfg(not(feature = "steam"))]
        app.add_systems(
            OnEnter(crate::AppState::MainMenu),
            |mut commands: Commands| {
                commands.remove_resource::<bevy_renet::netcode::NetcodeServerTransport>();
                commands.remove_resource::<bevy_renet::netcode::NetcodeClientTransport>();
                commands.remove_resource::<RenetClient>();
                commands.remove_resource::<RenetServer>();
                commands.remove_resource::<LivingPlayersWhoHaveDisconnectedSinceLastAction>();
            },
        );

        app.add_observer(
            sd_execute_action.run_if(
                resource_exists_and_equals(MultiplayerNetworkingMode::SingleDevice)
                    .and_then(in_state(crate::AppState::InGame)),
            ),
        );

        app.add_systems(OnEnter(AppState::PreGameLobby), |mut commands: Commands| {
            commands.insert_resource(LivingPlayersWhoHaveDisconnectedSinceLastAction(Vec::new()))
        });

        app.add_observer(hp_respond_to_server_events);

        app.add_observer(
            sd_end_turn.run_if(
                resource_exists_and_equals(MultiplayerNetworkingMode::SingleDevice)
                    .and_then(in_state(crate::AppState::InGame)),
            ),
        );
        app.add_observer(
            hp_acts
                .run_if(resource_exists::<RenetServer>.and_then(in_state(crate::AppState::InGame))),
        );
        app.add_observer(
            hp_ends_turn
                .run_if(resource_exists::<RenetServer>.and_then(in_state(crate::AppState::InGame))),
        );

        app.add_observer(
            cl_act
                .run_if(resource_exists::<RenetClient>.and_then(in_state(crate::AppState::InGame))),
        );
        app.add_observer(
            cl_end_turn
                .run_if(resource_exists::<RenetClient>.and_then(in_state(crate::AppState::InGame))),
        );

        app.add_systems(Update, hp_server.run_if(resource_exists::<RenetServer>));
        app.add_systems(
            Update,
            (cl_receive_message, cl_handle_disconnect).run_if(resource_exists::<RenetClient>),
        );
    }
}

#[cfg(feature = "steam")]
pub const STEAM_APP_ID: u32 = 480;

#[derive(Debug, Resource, PartialEq, Clone, Copy)]
pub enum MultiplayerNetworkingMode {
    SingleDevice,
    HostPlayer,
    Client,
}

#[derive(Debug, Resource)]
struct PlayerClientIds(Vec<NetworkIdAndPlayerIdRelation>);

#[derive(Debug)]
struct NetworkIdAndPlayerIdRelation {
    network_id: u64,
    player_id: u8,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum NetworkTransmission {
    InitialConnectionMessage {
        name: String,
        prefer_spectator: bool,
        version_number: u64,
    },
    ConnectionConfirmationMessage,
    StartGame(BoardSetupInstructions),
    GameplayTransmission(GameplayTransmission),
}
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum GameplayTransmission {
    PlayerAction(core_game_logic::requests::BackendRequest),
    KickPlayer(core_game_logic::players::PlayerId),
}

#[derive(Event, Debug)]
pub struct TryExecuteLoadedAction;

#[derive(Debug, Event)]
pub struct TryEndTurn;

fn sd_execute_action(
    _: On<TryExecuteLoadedAction>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: ResMut<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut request_log: ResMut<RequestLog>,
) {
    let Some(request): Option<RequestType> = loaded_action.as_ref().into() else {
        warn!("Tried to execute an action while none was loaded.");
        return;
    };

    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: request.clone(),
        },
        &mut log_world.0,
    ) {
        Ok(log) => {
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request,
            }));
            actor.into_inner().0 = log_world.0.resource::<ActivePlayer>().0;
            loaded_action.clear_action();
            effects_queue.append(log);
        }
        Err(err) => warn!("Action execution error: {}", err),
    }
}
/// Intended for use as an observer
pub fn sd_forfeit<T: Event>(
    _: On<T>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: ResMut<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut request_log: ResMut<RequestLog>,
) {
    let log = kick_player(actor.0, &mut log_world.0);

    request_log.write(GameplayTransmission::KickPlayer(actor.0));
    actor.into_inner().0 = log_world.0.resource::<ActivePlayer>().0;
    loaded_action.clear_action();
    effects_queue.append(log);
}

fn sd_end_turn(
    _: On<TryEndTurn>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: ResMut<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut request_log: ResMut<RequestLog>,
) {
    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: RequestType::EndTurn,
        },
        &mut log_world.0,
    ) {
        Ok(log) => {
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request: RequestType::EndTurn,
            }));
            actor.into_inner().0 = log_world.0.resource::<ActivePlayer>().0;
            loaded_action.clear_action();
            effects_queue.append(log);
        }
        Err(err) => warn!("Could not end turn: {}", err),
    }
}

fn hp_acts(
    _: On<TryExecuteLoadedAction>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: Res<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut server: ResMut<RenetServer>,
    mut request_log: ResMut<RequestLog>,
    mut disconnects_to_handle: ResMut<LivingPlayersWhoHaveDisconnectedSinceLastAction>,
    is_spectator: Res<IsSpectator>,
) -> Result<(), BevyError> {
    if is_spectator.0 {
        return Ok(());
    }

    let Some(request): Option<RequestType> = loaded_action.as_ref().into() else {
        warn!("Tried to execute an action while none was loaded.");
        return Ok(());
    };

    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: request.clone(),
        },
        &mut log_world.0,
    ) {
        Ok(log) => {
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request: request.clone(),
            }));
            loaded_action.clear_action();
            effects_queue.append(log);
            server.broadcast_message(
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                    GameplayTransmission::PlayerAction(BackendRequest {
                        acting_player: actor.0,
                        request,
                    }),
                ))?,
            );
            for player in disconnects_to_handle.0.drain(..) {
                server.broadcast_message(
                    DefaultChannel::ReliableOrdered,
                    postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                        GameplayTransmission::KickPlayer(player),
                    ))
                    .unwrap(),
                );

                effects_queue.append(core_game_logic::requests::kick_player(
                    player,
                    &mut log_world.0,
                ));

                request_log.write(GameplayTransmission::KickPlayer(player));
            }
        }
        Err(err) => warn!(
            "Action execution error: {}. Action was not sent to clients",
            err
        ),
    }
    Ok(())
}

fn hp_respond_to_server_events(
    event: On<RenetServerEvent>,
    mut connected_clients: ResMut<UsersOfServer>,
    mut banner_creator: MessageWriter<UserBannerMessage>,
    mut server: ResMut<RenetServer>,
    mut log_world: Option<ResMut<LogicalWorld>>,
    mut player_network_ids: Option<ResMut<PlayerClientIds>>,
    mut next_state: ResMut<NextState<crate::AppState>>,
    current_state: Res<State<AppState>>,
    mut disconnects_to_handle: ResMut<LivingPlayersWhoHaveDisconnectedSinceLastAction>,
    mut effects_queue: Option<ResMut<crate::inputs_interface::EffectsQueue>>,
    is_spectator: Res<IsSpectator>,
    mut operating_player: Option<ResMut<OperatingPlayer>>,
    mut loaded_action: Option<ResMut<ActionInputManager>>,
    mut request_log: Option<ResMut<RequestLog>>,
) {
    match **event {
        bevy_renet::renet::ServerEvent::ClientConnected { .. } => {
            #[cfg(debug_assertions)]
            info!("Client connected.");
            if *current_state.get() != AppState::PreGameLobby {
                banner_creator.write(UserBannerMessage {
                    text: "Server note: client connected".into(),
                    background_color: SLATE_700.into(),
                });
            }
        }
        bevy_renet::renet::ServerEvent::ClientDisconnected { client_id, .. } => {
            #[cfg(debug_assertions)]
            info!("Client disconected.");

            let Some(client_index) = connected_clients
                .clients
                .iter()
                .position(|&FullyConnectedClient { id, .. }| id == client_id)
            else {
                warn!("An unregistered client disconected from the game.");
                return;
            };

            banner_creator.write(UserBannerMessage {
                text: format!(
                    "Server note: {} disconnected",
                    connected_clients.clients.index(client_index).data.name
                ),
                background_color: SLATE_700.into(),
            });

            connected_clients.clients.swap_remove(client_index);

            let Some(players) = &mut player_network_ids else {
                return;
            };

            let Some(log_world) = log_world.as_mut() else {
                warn!(
                    "Server is running, but there is no coexistance between the player networking id the logical world."
                );
                return;
            };

            let Some(position) = players
                .0
                .iter()
                .position(|id_relation| id_relation.network_id == client_id)
            else {
                return;
            };

            let player_id = players.0[position].player_id;

            players.0.swap_remove(position);
            let Ok(player_id) = log_world.0.resource::<PlayerDirectory>().make_id(player_id) else {
                debug_assert!(
                    false,
                    "A client was listed as having a player ID that exceeded the number of players in the game."
                );
                next_state.set(AppState::MainMenu);
                return;
            };

            if core_game_logic::players::compute_player_state(
                &log_world.0,
                *log_world.0.resource::<PlayerDirectory>().get(player_id),
            ) == core_game_logic::players::LifeState::Dead
            {
                return;
            }

            let Some(effects_queue) = effects_queue.as_mut() else {
                warn!(
                    "Server is running, and there is a logical world, but there is no effects queue. This will cause desync between visual and logical worlds. Returnnig to main menu."
                );
                next_state.set(AppState::MainMenu);
                return;
            };

            let Some(operating_player) = operating_player.as_mut() else {
                warn!(
                    "Server is running, and there is a logical world, but there is no operating player. Returning to main menu."
                );
                next_state.set(AppState::MainMenu);
                return;
            };

            let Some(loaded_action) = loaded_action.as_mut() else {
                warn!(
                    "Server is running, and there is a logical world, but there is no action input manager. This will cause desync between visual and logical worlds. Returnnig to main menu."
                );
                next_state.set(AppState::MainMenu);
                return;
            };

            let Some(request_log) = request_log.as_mut() else {
                warn!(
                    "Server is running, and there is a logical world, but there is no request log. This may cause a server-client desync. Returnnig to main menu."
                );
                next_state.set(AppState::MainMenu);
                return;
            };

            if log_world.0.resource::<ActivePlayer>().0 == player_id {
                effects_queue.append(core_game_logic::requests::kick_player(
                    player_id,
                    &mut log_world.0,
                ));
                server.broadcast_message(
                    DefaultChannel::ReliableOrdered,
                    postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                        GameplayTransmission::KickPlayer(player_id),
                    ))
                    .unwrap(),
                );
                if is_spectator.0 {
                    operating_player.0 = log_world.0.resource::<ActivePlayer>().0
                }
                loaded_action.clear_action();
                request_log.write(GameplayTransmission::KickPlayer(player_id));
            } else {
                disconnects_to_handle.0.push(player_id);
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BoardSetupInstructions {
    pub board_size: PresetBoardSizes,
    pub player_names: [Option<String>; MAX_VISUAL_PLAYERS as usize],
    pub you_are_player: Option<u8>,
    pub random_features: RandomBoardFeatures,
}
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RandomBoardFeatures {
    pub initial_market_tiles: [Box<[u32]>; crate::functional_assets::LOGICAL_MARKETS.len()],
    pub initial_special_tiles: Box<[(Box<[u32]>, TileType)]>,
}

impl RandomBoardFeatures {
    #[inline]
    /// Note: this will give different outputs each time it is called.
    pub fn new(board_size: PresetBoardSizes) -> Self {
        let mut availible_tiles =
            (0..core_game_logic::tile_mapping::tiles_on_board(board_size.ring_count()))
                .collect::<Vec<_>>();
        let mut rng = rand::rng();

        let instances_of_each_market = match board_size {
            PresetBoardSizes::Small => 1,
            PresetBoardSizes::Regular => 2,
            PresetBoardSizes::Large => 4,
        };

        let market_tiles = LOGICAL_MARKETS.map(|_| {
            (0..instances_of_each_market)
                .map(|_| {
                    let index = rand::RngExt::random_range(&mut rng, 0..availible_tiles.len());
                    availible_tiles.swap_remove(index)
                })
                .collect::<Box<[_]>>()
        });

        let gold_tiles = (
            (0..match board_size {
                PresetBoardSizes::Small => 3,
                PresetBoardSizes::Regular => 5,
                PresetBoardSizes::Large => 10,
            })
                .map(|_| {
                    let index = rand::RngExt::random_range(&mut rng, 0..availible_tiles.len());
                    availible_tiles.swap_remove(index)
                })
                .collect::<Box<[_]>>(),
            TileType::Gold,
        );

        RandomBoardFeatures {
            initial_market_tiles: market_tiles,
            initial_special_tiles: Box::new([gold_tiles]),
        }
    }
}

/// This is intended to be used as an observer.
pub fn hp_start_game<T: Event>(
    _: On<T>,
    mut server: ResMut<RenetServer>,
    board_size: Res<PresetBoardSizes>,
    mut commands: Commands,
    mut asset_server: ResMut<AssetServer>,
    server_users: Res<UsersOfServer>,
    host_prefers_to_spectate: Res<IsSpectator>,
    mut state: ResMut<NextState<crate::AppState>>,
) -> Result<(), BevyError> {
    const _: () = {
        assert!(MAX_VISUAL_PLAYERS >= 1);
    };

    let mut players_added = 0;

    let host_name = &server_users.host_name;

    let player_names: Box<[String]> = if host_prefers_to_spectate.0 {
        server_users
            .clients
            .iter()
            .filter(|client| !client.data.prefer_spectator)
            .take(MAX_VISUAL_PLAYERS as usize)
            .map(|client| client.data.name.clone())
            .collect::<_>()
    } else {
        std::iter::once(host_name.clone())
            .chain(
                server_users
                    .clients
                    .iter()
                    .filter(|client| !client.data.prefer_spectator)
                    .take(MAX_VISUAL_PLAYERS as usize - 1)
                    .map(|client| client.data.name.clone()),
            )
            .collect::<_>()
    };

    let random_features = RandomBoardFeatures::new(*board_size);

    create_board(
        &mut commands,
        &mut asset_server,
        BoardSetupInstructions {
            board_size: *board_size,
            player_names: std::array::from_fn(|i| player_names.get(i).cloned()),
            you_are_player: if host_prefers_to_spectate.0 {
                None
            } else {
                players_added += 1;
                Some(0)
            },
            random_features: random_features.clone(),
        },
    )?;

    state.set(crate::AppState::InGame);

    let mut player_networking_client_ids = PlayerClientIds(Vec::new());

    for FullyConnectedClient {
        data: UserData {
            prefer_spectator, ..
        },
        id,
    } in &server_users.clients
    {
        if *prefer_spectator || players_added >= MAX_VISUAL_PLAYERS {
            // connect them as a spectator
            server.send_message(
                *id,
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::StartGame(BoardSetupInstructions {
                    board_size: *board_size,
                    player_names: std::array::from_fn(|i| player_names.get(i).cloned()),
                    you_are_player: None,
                    random_features: random_features.clone(),
                }))
                .unwrap(),
            );
        } else {
            //connect them as a player
            server.send_message(
                *id,
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::StartGame(BoardSetupInstructions {
                    board_size: *board_size,
                    player_names: std::array::from_fn(|i| player_names.get(i).cloned()),
                    you_are_player: Some(players_added),
                    random_features: random_features.clone(),
                }))
                .unwrap(),
            );
            player_networking_client_ids
                .0
                .push(NetworkIdAndPlayerIdRelation {
                    network_id: *id,
                    player_id: players_added,
                });
            players_added += 1;
        }
    }

    commands.insert_resource(player_networking_client_ids);
    Ok(())
}

fn hp_ends_turn(
    _: On<TryEndTurn>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: Res<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut server: ResMut<RenetServer>,
    mut request_log: ResMut<RequestLog>,
    mut disconnects_to_handle: ResMut<LivingPlayersWhoHaveDisconnectedSinceLastAction>,
    is_spectator: Res<IsSpectator>,
) -> Result<(), BevyError> {
    if is_spectator.0 {
        return Ok(());
    }

    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: RequestType::EndTurn,
        },
        &mut log_world.0,
    ) {
        Ok(log) => {
            loaded_action.clear_action();
            effects_queue.append(log);
            server.broadcast_message(
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                    GameplayTransmission::PlayerAction(BackendRequest {
                        acting_player: actor.0,
                        request: RequestType::EndTurn,
                    }),
                ))?,
            );
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request: RequestType::EndTurn,
            }));
            for player in disconnects_to_handle.0.drain(..) {
                server.broadcast_message(
                    DefaultChannel::ReliableOrdered,
                    postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                        GameplayTransmission::KickPlayer(player),
                    ))
                    .unwrap(),
                );

                effects_queue.append(core_game_logic::requests::kick_player(
                    player,
                    &mut log_world.0,
                ));

                request_log.write(GameplayTransmission::KickPlayer(player));
            }
        }
        Err(err) => warn!(
            "End turn error: {}. End Turn request was not sent to clients",
            err
        ),
    }
    Ok(())
}

#[derive(Debug, Resource)]
pub struct UsersOfServer {
    host_name: String,
    clients: Vec<FullyConnectedClient>,
}

impl UsersOfServer {
    #[inline]
    pub fn host_name(&self) -> &String {
        &self.host_name
    }

    pub fn clients(&self) -> &[FullyConnectedClient] {
        &self.clients
    }
}

impl UsersOfServer {
    pub fn new_with_host(host_name: String) -> Self {
        Self {
            host_name,
            clients: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub struct UserData {
    pub name: String,
    pub prefer_spectator: bool,
}

#[derive(Debug, Resource, Default)]
pub struct IsSpectator(pub bool);

#[derive(Debug)]
pub struct FullyConnectedClient {
    pub data: UserData,
    id: u64,
}

#[derive(Debug, Resource)]
struct LivingPlayersWhoHaveDisconnectedSinceLastAction(Vec<PlayerId>);

fn hp_server(
    mut server: ResMut<RenetServer>,
    mut connected_clients: ResMut<UsersOfServer>,
    mut request_log: Option<ResMut<RequestLog>>,
    mut effects_queue: Option<ResMut<crate::inputs_interface::EffectsQueue>>,
    mut log_world: Option<ResMut<LogicalWorld>>,
    mut loaded_action: Option<ResMut<ActionInputManager>>,
    mut operating_player: Option<ResMut<OperatingPlayer>>,
    mut state: ResMut<NextState<AppState>>,
    spectator: Res<IsSpectator>,
    player_id_with_network_ids: Option<Res<PlayerClientIds>>,
    mut disconnects_to_handle: ResMut<LivingPlayersWhoHaveDisconnectedSinceLastAction>,
) {
    for message_from_client_id in server.clients_id() {
        while let Some(message) =
            server.receive_message(message_from_client_id, DefaultChannel::ReliableOrdered)
        {
            let Ok(transmission) = postcard::from_bytes::<NetworkTransmission>(&message) else {
                warn!(
                    "Could not deserialize message from client {:?}",
                    message_from_client_id
                );
                continue;
            };

            match transmission {
                NetworkTransmission::InitialConnectionMessage {
                    name,
                    prefer_spectator,
                    version_number,
                } => {
                    if version_number != VERSION_NUMBER {
                        server.disconnect(message_from_client_id);
                        continue;
                    }
                    connected_clients.clients.push(FullyConnectedClient {
                        data: UserData {
                            name,
                            prefer_spectator,
                        },
                        id: message_from_client_id,
                    });

                    server.send_message(
                        message_from_client_id,
                        DefaultChannel::ReliableOrdered,
                        postcard::to_stdvec(&NetworkTransmission::ConnectionConfirmationMessage)
                            .unwrap(),
                    );

                    if let Some(request_log) = &request_log {
                        server.send_message(
                            message_from_client_id,
                            DefaultChannel::ReliableOrdered,
                            postcard::to_stdvec(&NetworkTransmission::StartGame(
                                request_log.starting_state().clone(),
                            ))
                            .unwrap(),
                        );

                        request_log
                            .slice()
                            .iter()
                            .for_each(|gameplay_transmission| {
                                server.send_message(
                                    message_from_client_id,
                                    DefaultChannel::ReliableOrdered,
                                    postcard::to_stdvec(
                                        &NetworkTransmission::GameplayTransmission(
                                            gameplay_transmission.clone(),
                                        ),
                                    )
                                    .unwrap(),
                                );
                            });
                    }
                }
                NetworkTransmission::GameplayTransmission(GameplayTransmission::PlayerAction(
                    backend_request,
                )) if let Some(log_world) = &mut log_world
                    && let Some(effects_queue) = &mut effects_queue
                    && let Some(request_log) = &mut request_log
                    && let Some(loaded_action) = &mut loaded_action
                    && let Some(operating_player) = &mut operating_player
                    && let Some(player_id_with_network_ids) = &player_id_with_network_ids =>
                {
                    if let Some(sender_ids) = player_id_with_network_ids
                        .0
                        .iter()
                        .find(|network_id| network_id.network_id == message_from_client_id)
                    {
                        if sender_ids.player_id != backend_request.acting_player.id() {
                            error!(
                                "Server/client desync. Client {} requested to accomplish the following action {:?} which the server found to be invalid because it thought the client was a different player than the client claimed to be.",
                                message_from_client_id, backend_request
                            );
                            state.set(AppState::MainMenu);
                        }
                    } else {
                        error!(
                            "Server/client desync. Client {} (network id) requested to accomplish the following action {:?} which the server found to be invalid because the client is not a player.",
                            message_from_client_id, backend_request
                        );
                        state.set(AppState::MainMenu);
                    }

                    match try_consume_request(backend_request.clone(), &mut log_world.0) {
                        Ok(change_log) => {
                            server.broadcast_message_except(
                                message_from_client_id,
                                DefaultChannel::ReliableOrdered,
                                message,
                            );
                            loaded_action.clear_action();
                            effects_queue.append(change_log);
                            request_log.write(GameplayTransmission::PlayerAction(backend_request));
                            for player in disconnects_to_handle.0.drain(..) {
                                server.broadcast_message(
                                    DefaultChannel::ReliableOrdered,
                                    postcard::to_stdvec(
                                        &NetworkTransmission::GameplayTransmission(
                                            GameplayTransmission::KickPlayer(player),
                                        ),
                                    )
                                    .unwrap(),
                                );
                                effects_queue.append(core_game_logic::requests::kick_player(
                                    player,
                                    &mut log_world.0,
                                ));

                                request_log.write(GameplayTransmission::KickPlayer(player));
                            }
                            if spectator.0 {
                                operating_player.0 = log_world.0.resource::<ActivePlayer>().0;
                            }
                        }
                        Err(err) => {
                            #[cfg(debug_assertions)]
                            error!(
                                "Server/client desync. Client {} requested to accomplish the following action {:?} which the server found to be invalid according to this error {:?}.",
                                message_from_client_id, backend_request, err
                            );
                            #[cfg(not(debug_assertions))]
                            state.set(AppState::MainMenu);
                        }
                    }
                }
                _ => {
                    #[cfg(debug_assertions)]
                    warn!(
                        "Client sent a message type that they were not allowed to, or at least that they could not send at this time: {:?}.",
                        transmission
                    )
                }
            }
        }
    }
}

fn cl_act(
    _: On<TryExecuteLoadedAction>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: Res<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut client: ResMut<RenetClient>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut request_log: If<ResMut<RequestLog>>,
    is_spectator: Res<IsSpectator>,
) {
    if is_spectator.0 {
        return;
    }

    let Some(request): Option<RequestType> = loaded_action.as_ref().into() else {
        warn!("Tried to execute an action while none was loaded.");
        return;
    };

    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: request.clone(),
        },
        &mut log_world.0,
    ) {
        Ok(change_log) => {
            effects_queue.append(change_log);
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request: request.clone(),
            }));
            loaded_action.clear_action();
            client.send_message(
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                    GameplayTransmission::PlayerAction(BackendRequest {
                        acting_player: actor.0,
                        request,
                    }),
                ))
                .unwrap(),
            );
        }
        Err(err) => {
            #[cfg(debug_assertions)]
            warn!(
                "Action execution error: {}. Action was not sent to the server.",
                err
            )
        }
    }
}

fn cl_end_turn(
    _: On<TryEndTurn>,
    mut loaded_action: ResMut<ActionInputManager>,
    actor: Res<OperatingPlayer>,
    mut log_world: ResMut<LogicalWorld>,
    mut client: ResMut<RenetClient>,
    mut effects_queue: ResMut<crate::inputs_interface::EffectsQueue>,
    mut request_log: If<ResMut<RequestLog>>,
    is_spectator: Res<IsSpectator>,
) {
    if is_spectator.0 {
        return;
    }

    match try_consume_request(
        BackendRequest {
            acting_player: actor.0,
            request: RequestType::EndTurn,
        },
        &mut log_world.0,
    ) {
        Ok(change_log) => {
            effects_queue.append(change_log);
            request_log.write(GameplayTransmission::PlayerAction(BackendRequest {
                acting_player: actor.0,
                request: RequestType::EndTurn,
            }));
            loaded_action.clear_action();
            client.send_message(
                DefaultChannel::ReliableOrdered,
                postcard::to_stdvec(&NetworkTransmission::GameplayTransmission(
                    GameplayTransmission::PlayerAction(BackendRequest {
                        acting_player: actor.0,
                        request: RequestType::EndTurn,
                    }),
                ))
                .unwrap(),
            );
        }
        Err(err) => {
            #[cfg(debug_assertions)]
            warn!(
                "Action execution error: {}. Action was not sent to the server.",
                err
            )
        }
    }
}

fn cl_receive_message(
    mut client: ResMut<RenetClient>,
    mut log_world: Option<ResMut<LogicalWorld>>,
    mut commands: Commands,
    mut asset_server: ResMut<AssetServer>,
    mut request_log: Option<ResMut<RequestLog>>,
    mut effects_queue: Option<ResMut<crate::inputs_interface::EffectsQueue>>,
    mut loaded_action: Option<ResMut<ActionInputManager>>,
    mut spectator: ResMut<IsSpectator>,
    mut state: ResMut<NextState<crate::AppState>>,
    mut operating_player: Option<ResMut<OperatingPlayer>>,
) -> Result<(), BevyError> {
    while let Some(message) = client.receive_message(DefaultChannel::ReliableOrdered) {
        let Ok(transmission) = postcard::from_bytes::<NetworkTransmission>(&message) else {
            warn!("Client received message it could not deserialize.");
            continue;
        };
        match transmission {
            NetworkTransmission::ConnectionConfirmationMessage => {
                commands.trigger(DeviceWelcomedByServer);
            }
            NetworkTransmission::StartGame(board_setup_instructions) => {
                if log_world.is_some() {
                    warn!(
                        "Received an instruction to set up a board when a logical world already existed."
                    );
                    continue;
                }

                spectator.0 = board_setup_instructions.you_are_player.is_none();

                state.set(crate::AppState::InGame);
                create_board(&mut commands, &mut asset_server, board_setup_instructions)?;
                return Ok(());
            }

            NetworkTransmission::GameplayTransmission(gameplay_transmission)
                if let Some(log_world) = &mut log_world
                    && let Some(effects_queue) = &mut effects_queue
                    && let Some(request_log) = &mut request_log
                    && let Some(loaded_action) = &mut loaded_action
                    && let Some(operating_player) = &mut operating_player =>
            {
                match gameplay_transmission {
                    GameplayTransmission::PlayerAction(backend_request) => {
                        match try_consume_request(backend_request.clone(), &mut log_world.0) {
                            Ok(change_log) => {
                                effects_queue.append(change_log);
                                request_log
                                    .write(GameplayTransmission::PlayerAction(backend_request));
                                loaded_action.clear_action();
                                if spectator.0 {
                                    operating_player.0 = log_world.0.resource::<ActivePlayer>().0;
                                }
                            }
                            #[cfg(debug_assertions)]
                            Err(err) => panic!(
                                "Server/client desync. Client thought server's transmitted action was invalid. Error was: {:?}.",
                                err
                            ),
                            #[cfg(not(debug_assertions))]
                            Err(_) => {
                                state.set(AppState::MainMenu);
                                return Ok(());
                            }
                        }
                    }
                    GameplayTransmission::KickPlayer(player_id) => {
                        effects_queue.append(core_game_logic::requests::kick_player(
                            player_id,
                            &mut log_world.0,
                        ));
                        request_log.write(gameplay_transmission);
                        loaded_action.clear_action();
                        if spectator.0 {
                            operating_player.0 = log_world.0.resource::<ActivePlayer>().0;
                        }
                    }
                }
            }
            _ => warn!("Received unexpected message from server."),
        }
    }

    Ok(())
}

fn cl_handle_disconnect(client: Res<RenetClient>, mut state: ResMut<NextState<crate::AppState>>) {
    if client.is_disconnected() {
        state.set(crate::AppState::MainMenu);
    }
}

#[derive(Debug, Event)]
pub struct DeviceWelcomedByServer;
