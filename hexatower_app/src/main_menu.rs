use std::marker::PhantomData;
#[cfg(not(feature = "steam"))]
use std::net::{SocketAddr, UdpSocket};
#[cfg(not(feature = "steam"))]
use std::time::SystemTime;

use bevy::color::palettes::tailwind::*;
use bevy::ecs::component::Mutable;
use bevy::prelude::*;
#[cfg(not(feature = "steam"))]
use bevy::text::{EditableText, TextCursorStyle};
#[cfg(not(feature = "steam"))]
use bevy_renet::netcode::{
    ClientAuthentication, NetcodeClientTransport, NetcodeServerTransport, ServerAuthentication,
    ServerConfig,
};
use bevy_renet::renet::{ConnectionConfig, DefaultChannel};
use bevy_renet::{RenetClient, RenetServer};
use core_game_logic::players::PlayerData;
use core_game_logic::tile_mapping::tiles_on_board;
use core_game_logic::tiles::TileType;
use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::{VERSION_NUMBER, functional_assets};

use crate::cameras::{MainMenuCam, spawn_main_menu_cam};
use crate::functional_assets::{LOGICAL_MARKETS, create_board};
#[cfg(not(feature = "steam"))]
use crate::inputs_interface::HOST_CLIENT_ID;
use crate::multiplayer::{ConnectedClients, NetworkTransmission};
use crate::{
    AppState,
    multiplayer::MultiplayerNetworkingMode,
    ui_panels::{self, UNIVERSAL_BACKGROUND, UNIVERSAL_BORDER_WIDTH},
};

pub struct MainMenuAndLobbyPluggin;

impl Plugin for MainMenuAndLobbyPluggin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::MainMenu),
            render_main_menu.after(spawn_main_menu_cam),
        );
        app.add_systems(
            OnEnter(AppState::ParametersScreen),
            render_parameters_screen_if_not_joining_game,
        );
        app.add_systems(
            OnEnter(AppState::PreGame),
            render_pregame_if_server.run_if(
                resource_exists::<RenetServer>
                    .and_then(resource_exists_and_changed::<ConnectedClients>),
            ),
        );

        app.add_systems(
            OnEnter(AppState::PreGame),
            render_pre_game_if_client.run_if(resource_exists_and_equals(
                MultiplayerNetworkingMode::Client,
            )),
        );

        app.add_systems(
            Update,
            render_client_connection_status_during_pregame.run_if(
                in_state(AppState::PreGame).and_then(resource_exists_and_changed::<RenetClient>),
            ),
        );

        app.add_systems(
            Update,
            render_pregame_if_server.run_if(
                in_state(AppState::PreGame).and_then(
                    resource_exists::<RenetServer>
                        .and_then(resource_exists_and_changed::<ConnectedClients>),
                ),
            ),
        );

        app.add_systems(
            Update,
            get_client_info.run_if(
                in_state(AppState::PreGame).and_then(resource_exists_and_changed::<RenetServer>),
            ),
        );
    }
}

const HEADER_SIZE: FontSize = FontSize::Vh(6.0);

const BUTTON_TEXT_SIZE: FontSize = FontSize::Vh(6.0);
const BUTTON_HEIGHT: Val = Val::Vh(10.0);

fn render_main_menu(mut commands: Commands, camera: Single<Entity, With<MainMenuCam>>) {
    let source_node = commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceAround,
                ..default()
            },
            BackgroundColor(UNIVERSAL_BACKGROUND),
            MenusBackgroundNode,
            UiTargetCamera(camera.entity()),
        ))
        .id();

    commands.spawn((
        ChildOf(source_node),
        Text::new("Hexatower"),
        TextFont::from_font_size(HEADER_SIZE),
    ));

    let button_bundle = (
        ChildOf(source_node),
        Node {
            width: Val::Percent(60.0),
            height: BUTTON_HEIGHT,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        ui_panels::hoverable_elements::create_hoverable_ui_bundle(
            BorderColor::all(SLATE_800),
            BackgroundColor(SLATE_700.into()),
            BorderColor::all(SLATE_500),
            BackgroundColor(SLATE_600.into()),
        ),
    );

    commands
        .spawn((
            button_bundle.clone(),
            children![(
                Text::new("Join Game"),
                TextFont::from_font_size(BUTTON_TEXT_SIZE),
            )],
        ))
        .observe(
            |_: On<Pointer<Click>>,
             mut commands: Commands,
             mut state: ResMut<NextState<AppState>>| {
                commands.insert_resource(MultiplayerNetworkingMode::Client);
                state.set(AppState::ParametersScreen);
            },
        );

    commands
        .spawn((
            button_bundle.clone(),
            children![(
                Text::new("Host and Play"),
                TextFont::from_font_size(BUTTON_TEXT_SIZE),
            )],
        ))
        .observe(
            |_: On<Pointer<Click>>,
             mut commands: Commands,
             mut state: ResMut<NextState<AppState>>| {
                commands.insert_resource(MultiplayerNetworkingMode::HostPlayer);
                state.set(AppState::ParametersScreen);
            },
        );

    commands
        .spawn((
            button_bundle.clone(),
            children![(
                Text::new("Exit"),
                TextFont::from_font_size(BUTTON_TEXT_SIZE),
            )],
        ))
        .observe(|_: On<Pointer<Click>>, mut commands: Commands| {
            commands.write_message(AppExit::Success);
        });
}

#[derive(Debug, Component)]
struct MenusBackgroundNode;

#[cfg(feature = "steam")]
#[derive(Resource)]
pub struct UserSteamInfo(bevy_renet::steam::steamworks::Client);

fn render_parameters_screen_if_not_joining_game(
    networking_mode: Res<MultiplayerNetworkingMode>,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
    mut commands: Commands,
) {
    commands.entity(background_node.entity()).despawn_children();

    #[cfg(not(feature = "steam"))]
    #[derive(Debug, Component)]
    struct ServerIpAdressCollectionNode;
    #[cfg(not(feature = "steam"))]
    #[derive(Debug, Component)]
    struct GamertagCollectionNode;
    #[cfg(not(feature = "steam"))]
    #[derive(Debug, Component)]
    struct ClientIpAdressCollectionNode;

    match *networking_mode {
        MultiplayerNetworkingMode::SingleDevice => todo!(),
        MultiplayerNetworkingMode::HostPlayer => {
            commands.spawn((
                ChildOf(background_node.entity()),
                Text::new("Host Game"),
                TextFont::from_font_size(HEADER_SIZE),
            ));
            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("IP address and port of server:"),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        ServerIpAdressCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(25),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));
            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("IP address and port to receive client messages on:"),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        ClientIpAdressCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(25),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));
            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("Display name. Enter a title fit for a king."),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        GamertagCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(15),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));

            let board_size_ui = display_clickthrough_selectors::<PresetBoardSizes>(&mut commands);

            commands
                .entity(background_node.entity())
                .add_child(board_size_ui);

            let mut start_button = commands.spawn((
                ChildOf(background_node.entity()),
                Node {
                    width: Val::Percent(60.0),
                    height: BUTTON_HEIGHT,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                    BorderColor::all(SLATE_800),
                    BackgroundColor(SLATE_700.into()),
                    BorderColor::all(SLATE_500),
                    BackgroundColor(SLATE_600.into()),
                ),
                children![(
                    Text::new("Start Server"),
                    TextFont::from_font_size(BUTTON_TEXT_SIZE),
                )],
            ));

            #[cfg(not(feature = "steam"))]
            start_button.observe(
                |_: On<Pointer<Click>>,
                 mut commands: Commands,
                 server_adress: Single<&EditableText, With<ServerIpAdressCollectionNode>>,
                 name: Single<&EditableText, With<GamertagCollectionNode>>,
                 client_address: Single<&EditableText, With<ClientIpAdressCollectionNode>>,
                 mut state: ResMut<NextState<AppState>>| {
                    let Ok(server_addr) = server_adress.value().to_string().parse() else {
                        warn!("Invalid server IP adress");
                        return;
                    };

                    let Ok(client_addr) = client_address.value().to_string().parse::<SocketAddr>()
                    else {
                        warn!("Invalid client IP adress");
                        return;
                    };

                    if name.value().into_iter().len() > 15 {
                        warn!("Client's name is too long.");
                        return;
                    }

                    let Ok(initial_message) = postcard::to_stdvec::<NetworkTransmission>(
                        &NetworkTransmission::InitialConnectionMessage {
                            name: name.value().to_string(),
                            is_spectator: false,
                            version_number: VERSION_NUMBER,
                        },
                    ) else {
                        warn!("Could not serialize the clients name.");
                        return;
                    };

                    let socket = UdpSocket::bind(server_addr).unwrap();
                    let server_config = ServerConfig {
                        current_time: SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap(),
                        max_clients: 64,
                        protocol_id: VERSION_NUMBER,
                        public_addresses: vec![server_addr],
                        authentication: ServerAuthentication::Unsecure,
                    };

                    let host_server = RenetServer::new(ConnectionConfig::default());
                    commands.insert_resource(host_server);
                    let server_transport =
                        NetcodeServerTransport::new(server_config, socket).unwrap();
                    commands.insert_resource(server_transport);

                    let socket = UdpSocket::bind(client_addr).unwrap();
                    let current_time = SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap();
                    let authentication = ClientAuthentication::Unsecure {
                        server_addr,
                        client_id: HOST_CLIENT_ID,
                        user_data: None,
                        protocol_id: VERSION_NUMBER,
                    };

                    let client_transport =
                        NetcodeClientTransport::new(current_time, authentication, socket).unwrap();

                    commands.insert_resource(client_transport);

                    let mut client = RenetClient::new(ConnectionConfig::default());
                    client.0.send_message(
                        DefaultChannel::ReliableOrdered,
                        initial_message.into_boxed_slice(),
                    );
                    commands.insert_resource(client);

                    commands.insert_resource(InfoForConnectedClients(Vec::new()));

                    state.set(AppState::PreGame);
                },
            );

            #[cfg(feature = "steam")]
            start_button.observe(
                |_: On<Pointer<Click>>,
                 mut commands: Commands,
                 mut state: ResMut<NextState<AppState>>| {
                    use bevy_renet::steam::{SteamClientTransport, SteamServerConfig};

                    use crate::functional_assets::MAX_VISUAL_PLAYERS;

                    let user_info =
                        bevy_renet::steam::steamworks::Client::init_app(crate::STEAM_APP_ID)
                            .unwrap_or_else(|_| todo!());

                    let Ok(initial_message) = postcard::to_stdvec::<NetworkTransmission>(
                        &NetworkTransmission::InitialConnectionMessage {
                            name: user_info.friends().name(),
                            prefer_spectator: false,
                            version_number: VERSION_NUMBER,
                        },
                    ) else {
                        warn!("Could not serialize the clients name.");
                        return;
                    };

                    commands.insert_resource(UserSteamInfo(user_info.clone()));

                    let host_server = RenetServer::new(ConnectionConfig::default());
                    commands.insert_resource(host_server);

                    let server_transport = bevy_renet::steam::SteamServerTransport::new(
                        user_info.clone(),
                        SteamServerConfig {
                            max_clients: MAX_VISUAL_PLAYERS as usize,
                            access_permission: bevy_renet::steam::AccessPermission::FriendsOnly,
                        },
                    )
                    .unwrap();
                    commands.insert_resource(server_transport);

                    let user_id = user_info.user().steam_id();

                    let client_transport = SteamClientTransport::new(user_info, &user_id).unwrap();

                    commands.insert_resource(client_transport);

                    let mut client = RenetClient::new(ConnectionConfig::default());
                    client.0.send_message(
                        DefaultChannel::ReliableOrdered,
                        initial_message.into_boxed_slice(),
                    );
                    commands.insert_resource(client);

                    commands.insert_resource(ConnectedClients::default());

                    state.set(AppState::PreGame);
                },
            );
        }
        MultiplayerNetworkingMode::Client => {
            commands.spawn((
                ChildOf(background_node.entity()),
                Text::new("Join Game"),
                TextFont::from_font_size(HEADER_SIZE),
            ));

            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("IP address and port of host:"),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        ServerIpAdressCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(25),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));

            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("IP address and port to receive client messages on:"),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        ClientIpAdressCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(25),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));
            #[cfg(not(feature = "steam"))]
            commands.spawn((
                Node {
                    width: Val::Percent(25.0),
                    height: Val::Vh(7.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(background_node.entity()),
                children![
                    (
                        Text::new("Display name. Enter a title fit for a king."),
                        TextFont::from_font_size(FontSize::Vh(2.0)),
                    ),
                    (
                        Node {
                            width: Val::Percent(100.0),
                            border: px(2).all(),
                            ..Default::default()
                        },
                        GamertagCollectionNode,
                        BorderColor::from(Color::from(SLATE_700)),
                        EditableText {
                            visible_width: Some(10.),
                            allow_newlines: false,
                            max_characters: Some(15),
                            ..Default::default()
                        },
                        TextLayout::no_wrap(),
                        TextFont {
                            font_size: FontSize::Vh(4.0),
                            ..default()
                        },
                        TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));
            #[cfg(not(feature = "steam"))]
            commands
                .spawn((
                    ChildOf(background_node.entity()),
                    Node {
                        width: Val::Percent(60.0),
                        height: BUTTON_HEIGHT,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                        BorderColor::all(SLATE_800),
                        BackgroundColor(SLATE_700.into()),
                        BorderColor::all(SLATE_500),
                        BackgroundColor(SLATE_600.into()),
                    ),
                    children![(
                        Text::new("Join"),
                        TextFont::from_font_size(BUTTON_TEXT_SIZE),
                    )],
                ))
                .observe(
                    |_: On<Pointer<Click>>,
                     mut commands: Commands,
                     server_address: Single<&EditableText, With<ServerIpAdressCollectionNode>>,
                     name: Single<&EditableText, With<GamertagCollectionNode>>,
                     client_address: Single<&EditableText, With<ClientIpAdressCollectionNode>>,
                     mut state: ResMut<NextState<AppState>>| {
                        if name.value().into_iter().len() > 15 {
                            warn!("Client's name is too long.");
                            return;
                        }

                        let Ok(initial_message) =
                            postcard::to_stdvec(&NetworkTransmission::InitialConnectionMessage {
                                name: name.value().to_string(),
                                is_spectator: false,
                                version_number: VERSION_NUMBER,
                            })
                        else {
                            warn!("Could not serialize the clients name.");
                            return;
                        };

                        let Ok(server_addr) = server_address.value().to_string().parse() else {
                            warn!("Invalid IP adress");
                            return;
                        };

                        let Ok(client_addr) =
                            client_address.value().to_string().parse::<SocketAddr>()
                        else {
                            warn!("Invalid client IP adress");
                            return;
                        };

                        let mut client = RenetClient::new(ConnectionConfig::default());

                        let time = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .unwrap();

                        let authentication = ClientAuthentication::Unsecure {
                            server_addr,
                            client_id: rand::random::<u64>(),
                            user_data: None,
                            protocol_id: VERSION_NUMBER,
                        };

                        let socket = UdpSocket::bind(client_addr).unwrap();
                        let current_time = time;

                        let transport =
                            NetcodeClientTransport::new(current_time, authentication, socket)
                                .unwrap();

                        commands.insert_resource(transport);

                        state.set(AppState::PreGame);

                        client.0.send_message(
                            DefaultChannel::ReliableOrdered,
                            initial_message.into_boxed_slice(),
                        );

                        commands.insert_resource(client);
                    },
                );

            #[cfg(feature = "steam")]
            {
                commands.spawn((
                    ChildOf(background_node.entity()),
                    Text::new("Availible Friends"),
                    TextFont::from_font_size(FontSize::Vh(3.0)),
                ));

                let container_for_name_boxes = commands
                    .spawn((
                        ChildOf(background_node.entity()),
                        Node {
                            width: Val::Percent(100.0),
                            height: BUTTON_HEIGHT,
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        BorderColor::all(SLATE_800),
                    ))
                    .id();

                let user_info =
                    bevy_renet::steam::steamworks::Client::init_app(crate::STEAM_APP_ID)
                        .unwrap_or_else(|_| todo!());

                commands.insert_resource(UserSteamInfo(user_info.clone()));

                commands.spawn((
                    ChildOf(background_node.entity()),
                    Node {
                        width: Val::Percent(60.0),
                        height: BUTTON_HEIGHT,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        ..default()
                    },
                    ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                        BorderColor::all(SLATE_800),
                        BackgroundColor(SLATE_700.into()),
                        BorderColor::all(SLATE_500),
                        BackgroundColor(SLATE_600.into()),
                    ),
                    children![(
                        Text::new("Refresh List of Friends Playing Hexatower"),
                        TextFont::from_font_size(BUTTON_TEXT_SIZE),
                    )],
                )).observe(move |_: On<Pointer<Click>>, user_info: Res<UserSteamInfo>, mut commands: Commands| {

                    commands.entity(container_for_name_boxes).despawn_children();

                    for friend in user_info.0
                        .friends()
                        .get_friends(bevy_renet::steam::steamworks::FriendFlags::IMMEDIATE)
                    {
                        use crate::STEAM_APP_ID;

                        let Some(game) = friend.game_played() else {
                            continue;
                        };
                        if game.game.app_id().0 != STEAM_APP_ID {
                            continue;
                        }
                        let friend_id = friend.id();

                        commands
                            .spawn((
                                ChildOf(container_for_name_boxes),
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Vh(4.0),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                                    border_radius: BorderRadius::all(Val::Px(6.0)),
                                    ..default()
                                },
                                ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                                    BorderColor::all(SLATE_800),
                                    BackgroundColor(SLATE_700.into()),
                                    BorderColor::all(SLATE_500),
                                    BackgroundColor(SLATE_600.into()),
                                ),
                                children![(
                                    Text::new(friend.name()),
                                    TextFont::from_font_size(FontSize::Vh(2.0)),
                                )],
                            ))
                            .observe(
                                move |_: On<Pointer<Click>>,
                                 mut commands: Commands,
                                 user_info: Res<UserSteamInfo>,
                                 mut state: ResMut<NextState<AppState>>| {
                                    use bevy_renet::steam::SteamClientTransport;

                                    let Ok(initial_message) = postcard::to_stdvec(
                                        &NetworkTransmission::InitialConnectionMessage {
                                            name: user_info.0.friends().name(),
                                            prefer_spectator: false,
                                            version_number: VERSION_NUMBER,
                                        },
                                    ) else {
                                        warn!("Could not serialize the clients name.");
                                        return;
                                    };

                                    let mut client = RenetClient::new(ConnectionConfig::default());

                                    let transport =
                                        SteamClientTransport::new(user_info.0.clone(), &friend_id).unwrap();

                                    commands.insert_resource(transport);

                                    state.set(AppState::PreGame);

                                    client.0.send_message(
                                        DefaultChannel::ReliableOrdered,
                                        initial_message.into_boxed_slice(),
                                    );

                                    commands.insert_resource(client);
                                },
                            );}
                });

                for friend in user_info
                    .friends()
                    .get_friends(bevy_renet::steam::steamworks::FriendFlags::IMMEDIATE)
                {
                    use crate::STEAM_APP_ID;

                    let Some(game) = friend.game_played() else {
                        continue;
                    };
                    if game.game.app_id().0 != STEAM_APP_ID {
                        continue;
                    }
                    let friend_id = friend.id();

                    commands
                        .spawn((
                            ChildOf(container_for_name_boxes),
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Vh(4.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                                border_radius: BorderRadius::all(Val::Px(6.0)),
                                ..default()
                            },
                            ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                                BorderColor::all(SLATE_800),
                                BackgroundColor(SLATE_700.into()),
                                BorderColor::all(SLATE_500),
                                BackgroundColor(SLATE_600.into()),
                            ),
                            children![(
                                Text::new(friend.name()),
                                TextFont::from_font_size(FontSize::Vh(2.0)),
                            )],
                        ))
                        .observe(
                            move |_: On<Pointer<Click>>,
                             mut commands: Commands,
                             user_info: Res<UserSteamInfo>,
                             mut state: ResMut<NextState<AppState>>| {
                                use bevy_renet::steam::SteamClientTransport;

                                let Ok(initial_message) = postcard::to_stdvec(
                                    &NetworkTransmission::InitialConnectionMessage {
                                        name: user_info.0.friends().name(),
                                        prefer_spectator: false,
                                        version_number: VERSION_NUMBER,
                                    },
                                ) else {
                                    warn!("Could not serialize the clients name.");
                                    return;
                                };

                                let mut client = RenetClient::new(ConnectionConfig::default());

                                let transport =
                                    SteamClientTransport::new(user_info.0.clone(), &friend_id).unwrap();

                                commands.insert_resource(transport);

                                state.set(AppState::PreGame);

                                client.0.send_message(
                                    DefaultChannel::ReliableOrdered,
                                    initial_message.into_boxed_slice(),
                                );

                                commands.insert_resource(client);
                            },
                        );
                }
            }
        }
    }
}

pub trait ClickThroughSelector: Resource<Mutability = Mutable> + Default {
    fn next_option(&mut self);

    fn previous_option(&mut self);

    fn display_text(&self) -> String;
}
#[derive(Debug, Resource, Default, Serialize, Deserialize, Clone, Copy)]
pub enum PresetBoardSizes {
    Small,
    #[default]
    Regular,
    Large,
}

impl PresetBoardSizes {
    #[inline]
    pub fn ring_count(&self) -> u32 {
        match self {
            PresetBoardSizes::Small => 3,
            PresetBoardSizes::Regular => 4,
            PresetBoardSizes::Large => 5,
        }
    }
}

impl ClickThroughSelector for PresetBoardSizes {
    fn next_option(&mut self) {
        *self = match self {
            PresetBoardSizes::Small => Self::Regular,
            PresetBoardSizes::Regular => Self::Large,
            PresetBoardSizes::Large => Self::Small,
        };
    }

    fn previous_option(&mut self) {
        *self = match self {
            PresetBoardSizes::Small => Self::Large,
            PresetBoardSizes::Regular => Self::Small,
            PresetBoardSizes::Large => Self::Regular,
        };
    }

    fn display_text(&self) -> String {
        String::from(match self {
            PresetBoardSizes::Small => "Small (2p)",
            PresetBoardSizes::Regular => "Regular (3-4p)",
            PresetBoardSizes::Large => "Large (5+ p)",
        })
    }
}

pub fn display_clickthrough_selectors<C: ClickThroughSelector>(commands: &mut Commands) -> Entity {
    commands.insert_resource(C::default());

    const CENTER_FONTSIZE: FontSize = FontSize::Vh(3.0);

    let overall_box = commands
        .spawn(Node {
            width: Val::Vw(20.0),
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .id();

    let button_colors = ui_panels::hoverable_elements::create_hoverable_ui_bundle(
        BorderColor::all(SLATE_800),
        BackgroundColor(SLATE_600.into()),
        BorderColor::all(SLATE_500),
        BackgroundColor(SLATE_400.into()),
    );

    commands
        .spawn((
            ChildOf(overall_box),
            Node {
                height: Val::Percent(100.0),
                border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                border_radius: BorderRadius {
                    top_left: Val::Px(5.0),
                    bottom_left: Val::Px(5.0),
                    ..default()
                },
                ..default()
            },
            button_colors.clone(),
            children![(Text::new("<"), TextFont::from_font_size(CENTER_FONTSIZE),)],
        ))
        .observe(
            |_: On<Pointer<Click>>,
             mut resource: ResMut<C>,
             mut text: Single<&mut Text, With<EntityWithTextRepresentingResource<C>>>| {
                resource.previous_option();
                text.0 = resource.display_text();
            },
        );

    #[derive(Debug, Component)]
    struct EntityWithTextRepresentingResource<C: ClickThroughSelector>(PhantomData<C>);

    commands.spawn((
        ChildOf(overall_box),
        Node {
            flex_grow: 2.0,
            border: UiRect::top(UNIVERSAL_BORDER_WIDTH).with_bottom(UNIVERSAL_BORDER_WIDTH),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(SLATE_900.into()),
        BorderColor::all(SLATE_950),
        children![(
            Text::new(C::default().display_text()),
            TextFont::from_font_size(CENTER_FONTSIZE),
            EntityWithTextRepresentingResource::<C>(PhantomData)
        )],
    ));

    commands
        .spawn((
            ChildOf(overall_box),
            Node {
                height: Val::Percent(100.0),
                border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                border_radius: BorderRadius {
                    top_right: Val::Px(5.0),
                    bottom_right: Val::Px(5.0),
                    ..default()
                },
                ..default()
            },
            button_colors,
            children![(Text::new(">"), TextFont::from_font_size(CENTER_FONTSIZE),)],
        ))
        .observe(
            |_: On<Pointer<Click>>,
             mut resource: ResMut<C>,
             mut text: Single<&mut Text, With<EntityWithTextRepresentingResource<C>>>| {
                resource.next_option();
                text.0 = resource.display_text();
            },
        );

    overall_box
}

fn render_pregame_if_server(
    mut commands: Commands,
    client_info: Res<ConnectedClients>,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
) {
    commands.entity(background_node.entity()).despawn_children();

    commands.spawn((
        ChildOf(background_node.entity()),
        Text::new("Fully Connected Players"),
        TextFont::from_font_size(HEADER_SIZE),
    ));

    let player_name_displaybox = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                ..default()
            },
            ChildOf(background_node.entity()),
        ))
        .id();

    commands.spawn((
        ChildOf(background_node.entity()),
        Text::new("Fully Connected Spectators"),
        TextFont::from_font_size(HEADER_SIZE),
    ));

    let spectator_name_displaybox = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                ..default()
            },
            ChildOf(background_node.entity()),
        ))
        .id();

    let fully_connected_clients = client_info.slice();

    let mut player_count = 0;

    for &crate::multiplayer::FullyConnectedClient {
        name,
        perfer_spectator: prefer_spectator,
        ..
    } in fully_connected_clients
    {
        commands.spawn((
            ChildOf(if prefer_spectator {
                spectator_name_displaybox
            } else {
                player_count += 1;
                player_name_displaybox
            }),
            Text::new(name.clone()),
        ));
    }

    if player_count > 1 {
        commands
            .spawn((
                ChildOf(background_node.entity()),
                Node {
                    width: Val::Percent(60.0),
                    height: BUTTON_HEIGHT,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
                    border_radius: BorderRadius::all(Val::Px(6.0)),
                    ..default()
                },
                ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                    BorderColor::all(SLATE_800),
                    BackgroundColor(SLATE_700.into()),
                    BorderColor::all(SLATE_500),
                    BackgroundColor(SLATE_600.into()),
                ),
                children![(
                    Text::new("Start Match"),
                    TextFont::from_font_size(BUTTON_TEXT_SIZE),
                )],
            ))
            .observe(
                |_: On<Pointer<Click>>,
                 mut server: ResMut<RenetServer>,
                 client_info: Res<ConnectedClients>,
                 board_size: Res<PresetBoardSizes>,
                 mut commands: Commands| {
                    let mut player_names = Vec::new();
                    let mut player_client_ids = Vec::new();

                    for &FullyConnectedClient {
                        name,
                        client_id,
                        is_spectator,
                    } in client_info.slice()
                    {
                        if !is_spectator {
                            player_names.push(name.clone());
                            player_client_ids.push(*client_id);
                        }
                    }

                    let player_names = player_names.into_boxed_slice();
                    let player_client_ids = player_client_ids.into_boxed_slice();

                    let random_board_generation_info = RandomBoardFeatures::new(*board_size);

                    for client in server.clients_id() {
                        let start_game_transmission =
                            NetworkTransmission::StartGame(BoardSetupInstructions {
                                board_size: *board_size,
                                player_names: player_names.clone(),
                                you_are_player: player_client_ids
                                    .iter()
                                    .enumerate()
                                    .find(|(_, client_id)| client == **client_id)
                                    .map(|(index, _)| index as u8),
                                initial_market_tiles: random_board_generation_info
                                    .initial_market_tiles
                                    .clone(),
                                initial_special_tiles: random_board_generation_info
                                    .initial_special_tiles
                                    .clone(),
                            });

                        server.send_message(
                            client,
                            DefaultChannel::ReliableOrdered,
                            postcard::to_stdvec(&start_game_transmission).unwrap(),
                        );
                    }

                    commands.insert_resource(PlayerClientIds::new(player_client_ids));
                },
            );
    } else {
        commands.spawn((
            ChildOf(background_node.entity()),
            Text::new("Register at least two players to start the game."),
            TextFont::from_font_size(HEADER_SIZE),
        ));
    }
}

pub type PlayerClientIds = PlayerData<u64>;

fn get_client_info(
    mut server: ResMut<RenetServer>,
    mut fully_connected_clients: ResMut<InfoForConnectedClients>,
) {
    for client_id in server.clients_id() {
        if fully_connected_clients
            .0
            .iter()
            .find(
                |FullyConnectedClient {
                     client_id: connected_client_id,
                     ..
                 }| *connected_client_id == client_id,
            )
            .is_none()
        {
            while let Some(message) =
                server.receive_message(client_id, DefaultChannel::ReliableOrdered)
            {
                let Ok(NetworkTransmission::InitialConnectionMessage {
                    name,
                    prefer_spectator: is_spectator,
                    version_number,
                }) = postcard::from_bytes::<NetworkTransmission>(&message)
                else {
                    warn!(
                        "Received unexpected message from client with id {}. Either it could not be deserialized, or it was of an unexpected discriminant for this stage of the app's life.)",
                        client_id
                    );
                    continue;
                };

                info!(
                    "Received message from {} with client_id {}",
                    name, client_id
                );

                if version_number != VERSION_NUMBER {
                    warn!(
                        "Received initial connection message from client with id {}, but they were using a different version of the game.",
                        client_id
                    );
                    todo!()
                }

                fully_connected_clients.0.push(FullyConnectedClient {
                    name,
                    client_id,
                    is_spectator,
                });

                let confirmation_message =
                    postcard::to_stdvec(&NetworkTransmission::ConnectionConfirmationMessage)
                        .unwrap();

                server.send_message(
                    client_id,
                    DefaultChannel::ReliableOrdered,
                    confirmation_message,
                );
            }
        }
    }
}

fn render_pre_game_if_client(
    mut commands: Commands,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
) {
    commands.entity(background_node.entity()).despawn_children();

    commands.spawn((
        ChildOf(background_node.entity()),
        Text::new("Connecting to server..."),
        TextFont::from_font_size(HEADER_SIZE),
    ));
}

fn render_client_connection_status_during_pregame(
    mut commands: Commands,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
    networking_mode: Res<MultiplayerNetworkingMode>,
    mut client: ResMut<RenetClient>,
    mut asset_server: ResMut<AssetServer>,
    mut state: ResMut<NextState<AppState>>,
) {
    while let Some(message) = client.receive_message(DefaultChannel::ReliableOrdered) {
        if let Ok(transmission) = postcard::from_bytes::<NetworkTransmission>(&message) {
            match transmission {
                NetworkTransmission::ConnectionConfirmationMessage => {
                    if *networking_mode == MultiplayerNetworkingMode::HostPlayer {
                        println!("Host player/spectator is connected.");
                        continue;
                    }

                    commands.entity(background_node.entity()).despawn_children();

                    commands.spawn((
                        ChildOf(background_node.entity()),
                        Text::new("Waiting on host to start the game."),
                        TextFont::from_font_size(HEADER_SIZE),
                    ));
                }
                NetworkTransmission::StartGame(instructions) => {
                    state.set(AppState::InGame);
                    commands.entity(background_node.entity()).despawn();
                    create_board(&mut commands, &mut asset_server, instructions).unwrap()
                }
                NetworkTransmission::ActionDone(..) => unreachable!(),
                NetworkTransmission::InitialConnectionMessage { .. } => {
                    unreachable!()
                }
            }
        }
    }
}

// #[derive(Debug, Serialize, Deserialize, Clone)]
// pub struct BoardSetupInstructions {
//     pub board_size: PresetBoardSizes,
//     pub player_names: Box<[String]>,
//     pub you_are_player: Option<u8>,
//     pub initial_market_tiles: [Box<[u32]>; functional_assets::LOGICAL_MARKETS.len()],
//     pub initial_special_tiles: Box<[(Box<[u32]>, TileType)]>,
// }

// pub struct RandomBoardFeatures {
//     pub initial_market_tiles: [Box<[u32]>; functional_assets::LOGICAL_MARKETS.len()],
//     pub initial_special_tiles: Box<[(Box<[u32]>, TileType)]>,
// }

// impl RandomBoardFeatures {
//     #[inline]
//     fn new(board_size: PresetBoardSizes) -> Self {
//         let mut availible_tiles = (0..tiles_on_board(board_size.ring_count())).collect::<Vec<_>>();
//         let mut rng = rand::rng();

//         let instances_of_each_market = match board_size {
//             PresetBoardSizes::Small => 1,
//             PresetBoardSizes::Regular => 2,
//             PresetBoardSizes::Large => 4,
//         };

//         let market_tiles = LOGICAL_MARKETS.map(|_| {
//             (0..instances_of_each_market)
//                 .map(|_| {
//                     let index = rng.random_range(0..availible_tiles.len());
//                     availible_tiles.swap_remove(index)
//                 })
//                 .collect::<Box<[_]>>()
//         });

//         let gold_tiles = (
//             (0..match board_size {
//                 PresetBoardSizes::Small => 3,
//                 PresetBoardSizes::Regular => 5,
//                 PresetBoardSizes::Large => 10,
//             })
//                 .map(|_| {
//                     let index = rng.random_range(0..availible_tiles.len());
//                     availible_tiles.swap_remove(index)
//                 })
//                 .collect::<Box<[_]>>(),
//             TileType::Gold,
//         );

//         RandomBoardFeatures {
//             initial_market_tiles: market_tiles,
//             initial_special_tiles: Box::new([gold_tiles]),
//         }
//     }
// }
