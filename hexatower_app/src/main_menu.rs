use std::marker::PhantomData;

use crate::functional_assets::{MAX_VISUAL_PLAYERS, create_board};
use crate::{VERSION_NUMBER, multiplayer};
use bevy::color::palettes::tailwind::*;
use bevy::ecs::component::Mutable;
use bevy::prelude::*;
use bevy::text::EditableText;
use bevy_renet::RenetServer;
use bevy_renet::renet::ConnectionConfig;
use serde::{Deserialize, Serialize};

use crate::cameras::{MainMenuCam, spawn_main_menu_cam};
use crate::multiplayer::{
    BoardSetupInstructions, IsSpectator, RandomBoardFeatures, UserData, UsersOfServer,
};
use crate::{
    AppState,
    multiplayer::MultiplayerNetworkingMode,
    ui_panels::{self, UNIVERSAL_BACKGROUND, UNIVERSAL_BORDER_WIDTH},
};
/// Game states progress linearly from main menu -> parameters -> lobby -> in game -> end game. Additionally, any state can return to the main menu at any time.
pub struct MainMenuAndLobbyPluggin;

impl Plugin for MainMenuAndLobbyPluggin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::MainMenu),
            (
                render_main_menu.after(spawn_main_menu_cam),
                crate::functional_assets::destroy_post_main_menu_resources
                    .before(spawn_main_menu_cam),
            ),
        );
        app.add_systems(
            OnEnter(AppState::ParametersScreen),
            render_parameters_screen,
        );

        #[cfg(feature = "steam")]
        app.add_systems(
            Update,
            update_joinable_players_for_client_joining_through_steam.run_if(
                in_state(AppState::ParametersScreen).and_then(resource_exists_and_equals(
                    MultiplayerNetworkingMode::Client,
                )),
            ),
        );

        app.add_systems(
            OnEnter(AppState::PreGameLobby),
            render_pregame_if_server.run_if(
                resource_exists::<RenetServer>
                    .and_then(resource_exists_and_changed::<UsersOfServer>),
            ),
        );

        app.add_systems(
            OnEnter(AppState::PreGameLobby),
            render_pre_game_if_client.run_if(resource_exists_and_equals(
                MultiplayerNetworkingMode::Client,
            )),
        );

        app.add_systems(
            Update,
            render_pregame_if_server.run_if(
                in_state(AppState::PreGameLobby).and_then(
                    resource_exists::<RenetServer>
                        .and_then(resource_exists_and_changed::<UsersOfServer>),
                ),
            ),
        );

        app.add_systems(
            Update,
            render_pregame_if_single_device.run_if(in_state(AppState::ParametersScreen).and_then(
                resource_exists_and_equals(MultiplayerNetworkingMode::SingleDevice),
            )),
        );

        app.add_observer(client_notify_connection_success);
    }
}

const HEADER_SIZE: FontSize = FontSize::Vh(6.0);
const BUTTON_TEXT_SIZE: FontSize = FontSize::Vh(6.0);
const BUTTON_HEIGHT: Val = Val::Vh(10.0);

#[cfg(all(feature = "steam", feature = "dev_networking_helper"))]
compile_error!("Features for steam and dev_networking_helper are mutually exclusive.");

#[cfg(feature = "dev_networking_helper")]
const SERVER_ADDRESS: &str = "127.0.0.1:5000";

#[inline]
fn return_to_main_menu_button(
    commands: &mut Commands,
    parent: Entity,
    width: Val,
    height: Val,
    font: TextFont,
) {
    commands
        .spawn((
            ChildOf(parent),
            Node {
                width,
                height,
                justify_content: JustifyContent::Center,
                align_content: AlignContent::Center,
                ..default()
            },
            ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                BorderColor::all(SLATE_800),
                BackgroundColor(SLATE_700.into()),
                BorderColor::all(SLATE_500),
                BackgroundColor(SLATE_600.into()),
            ),
            children![(Text::new("Return to Main Menu"), font)],
        ))
        .observe(
            |_: On<Pointer<Click>>, mut state: ResMut<NextState<AppState>>| {
                state.set(AppState::MainMenu);
            },
        );
}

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
            DespawnOnEnter(AppState::MainMenu),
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
                Text::new("House Party"),
                TextFont::from_font_size(BUTTON_TEXT_SIZE),
            )],
        ))
        .observe(
            |_: On<Pointer<Click>>,
             mut commands: Commands,
             mut state: ResMut<NextState<AppState>>| {
                commands.insert_resource(MultiplayerNetworkingMode::SingleDevice);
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
#[derive(Debug, Component)]
struct SingleDeviceNameCollectionNode;

fn render_parameters_screen(
    networking_mode: Res<MultiplayerNetworkingMode>,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
    mut commands: Commands,
) {
    commands.entity(background_node.entity()).despawn_children();

    #[cfg(not(any(feature = "dev_networking_helper", feature = "steam")))]
    #[derive(Debug, Component)]
    struct ServerIpAdressCollectionNode;

    #[cfg(not(feature = "steam"))]
    #[derive(Debug, Component)]
    struct GamertagCollectionNode;

    match *networking_mode {
        MultiplayerNetworkingMode::SingleDevice => {
            commands.spawn((
                ChildOf(background_node.entity()),
                Text::new("Party Game"),
                TextFont::from_font_size(HEADER_SIZE),
            ));

            for i in 1..(MAX_VISUAL_PLAYERS + 1) {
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
                            Text::new(format!("Enter player {}'s name.", i)),
                            TextFont::from_font_size(FontSize::Vh(2.0)),
                        ),
                        (
                            Node {
                                width: Val::Percent(100.0),
                                border: px(2).all(),
                                ..Default::default()
                            },
                            BorderColor::from(Color::from(SLATE_700)),
                            bevy::text::EditableText {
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
                            bevy::text::TextCursorStyle::default(),
                            BackgroundColor(SLATE_800.into()),
                            SingleDeviceNameCollectionNode,
                        )
                    ],
                ));
            }

            let board_size_ui = display_clickthrough_selectors::<PresetBoardSizes>(&mut commands);

            commands
                .entity(background_node.entity())
                .add_child(board_size_ui);
        }
        MultiplayerNetworkingMode::HostPlayer => {
            commands.spawn((
                ChildOf(background_node.entity()),
                Text::new("Host Game"),
                TextFont::from_font_size(HEADER_SIZE),
            ));
            #[cfg(not(any(feature = "dev_networking_helper", feature = "steam")))]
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
                        bevy::text::EditableText {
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
                        bevy::text::TextCursorStyle::default(),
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
                        bevy::text::EditableText {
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
                        bevy::text::TextCursorStyle::default(),
                        BackgroundColor(SLATE_800.into()),
                    )
                ],
            ));

            let board_size_ui = display_clickthrough_selectors::<PresetBoardSizes>(&mut commands);

            commands
                .entity(background_node.entity())
                .add_child(board_size_ui);

            let spectator_ui = display_clickthrough_selectors::<IsSpectator>(&mut commands);
            commands
                .entity(background_node.entity())
                .add_child(spectator_ui);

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

            #[cfg(feature = "steam")]
            {
                start_button.observe(|_: On<Pointer<Click>>, mut commands: Commands| {
                    commands.queue(|world: &mut World| {
                        use bevy_renet::steam::{SteamServerConfig, SteamServerTransport};
                        world.insert_resource(RenetServer::new(ConnectionConfig::default()));

                        let steam_client = world
                            .non_send::<bevy_renet::steam::steamworks::Client>()
                            .clone();

                        let host_name = steam_client.friends().name();
                        world.insert_resource(UsersOfServer::new_with_host(host_name));

                        world.insert_non_send(
                            SteamServerTransport::new(
                                steam_client,
                                SteamServerConfig {
                                    max_clients: 10,
                                    access_permission:
                                        bevy_renet::steam::AccessPermission::FriendsOnly,
                                },
                            )
                            .unwrap(),
                        );

                        world
                            .resource_mut::<NextState<AppState>>()
                            .set(AppState::PreGameLobby);
                    })
                });
            }

            #[cfg(not(feature = "steam"))]
            start_button.observe(
                |_: On<Pointer<Click>>,
                 mut commands: Commands,
                 #[cfg(not(feature = "dev_networking_helper"))] server_adress: Single<
                    &bevy::text::EditableText,
                    With<ServerIpAdressCollectionNode>,
                >,
                 name: Single<&bevy::text::EditableText, With<GamertagCollectionNode>>,
                 mut state: ResMut<NextState<AppState>>| {
                    #[cfg(not(feature = "dev_networking_helper"))]
                    let Ok(server_addr) = server_adress.value().to_string().parse() else {
                        warn!("Invalid server IP adress");
                        return;
                    };

                    #[cfg(feature = "dev_networking_helper")]
                    let server_addr = SERVER_ADDRESS.to_string().parse().unwrap();

                    if name.value().into_iter().len() > 15 {
                        warn!("Client's name is too long.");
                        return;
                    }

                    let socket = std::net::UdpSocket::bind(server_addr).unwrap();
                    let server_config = bevy_renet::netcode::ServerConfig {
                        current_time: std::time::SystemTime::now()
                            .duration_since(std::time::SystemTime::UNIX_EPOCH)
                            .unwrap(),
                        max_clients: 64,
                        protocol_id: VERSION_NUMBER,
                        public_addresses: vec![server_addr],
                        authentication: bevy_renet::netcode::ServerAuthentication::Unsecure,
                    };

                    let host_server = RenetServer::new(ConnectionConfig::default());
                    commands.insert_resource(host_server);
                    let server_transport =
                        bevy_renet::netcode::NetcodeServerTransport::new(server_config, socket)
                            .unwrap();
                    commands.insert_resource(server_transport);

                    commands
                        .insert_resource(UsersOfServer::new_with_host(name.value().to_string()));

                    state.set(AppState::PreGameLobby);
                },
            );

            return_to_main_menu_button(
                &mut commands,
                background_node.entity(),
                Val::Percent(25.0),
                Val::Vh(7.0),
                TextFont::from_font_size(FontSize::Vh(2.0)),
            );
        }
        MultiplayerNetworkingMode::Client => {
            commands.spawn((
                ChildOf(background_node.entity()),
                Text::new("Join Game"),
                TextFont::from_font_size(HEADER_SIZE),
            ));

            let spectator_ui = display_clickthrough_selectors::<IsSpectator>(&mut commands);
            commands
                .entity(background_node.entity())
                .add_child(spectator_ui);

            #[cfg(feature = "steam")]
            {
                use std::time::Duration;

                commands.spawn((
                    ChildOf(background_node.entity()),
                    Text::new("Joinable Friends"),
                    TextFont::from_font_size(HEADER_SIZE),
                ));

                commands.spawn((
                    ChildOf(background_node.entity()),
                    FriendsPlayingContainer,
                    Node {
                        width: Val::Percent(90.0),
                        scrollbar_width: 5.0,
                        flex_direction: FlexDirection::Column,
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                ));

                let mut timer = Timer::new(Duration::from_secs_f32(10.0), TimerMode::Repeating);
                timer.almost_finish();

                commands.insert_resource(RefreshJoinableFriendsListTimer(timer));
            }

            #[cfg(not(feature = "steam"))]
            {
                #[cfg(not(feature = "dev_networking_helper"))]
                #[derive(Debug, Component)]
                struct ClientIpAdressCollectionNode;

                #[cfg(not(feature = "dev_networking_helper"))]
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
                            bevy::text::EditableText {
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
                            bevy::text::TextCursorStyle::default(),
                            BackgroundColor(SLATE_800.into()),
                        )
                    ],
                ));
                #[cfg(not(feature = "dev_networking_helper"))]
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
                            bevy::text::EditableText {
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
                            bevy::text::TextCursorStyle::default(),
                            BackgroundColor(SLATE_800.into()),
                        )
                    ],
                ));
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
                            bevy::text::EditableText {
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
                            bevy::text::TextCursorStyle::default(),
                            BackgroundColor(SLATE_800.into()),
                        )
                    ],
                ));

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
                         #[cfg(not(feature = "dev_networking_helper"))] server_address: Single<
                            &bevy::text::EditableText,
                            With<ServerIpAdressCollectionNode>,
                        >,
                         name: Single<&bevy::text::EditableText, With<GamertagCollectionNode>>,
                         #[cfg(not(feature = "dev_networking_helper"))] client_address: Single<
                            &bevy::text::EditableText,
                            With<ClientIpAdressCollectionNode>,
                        >,
                         is_spectator: Res<IsSpectator>,
                         mut state: ResMut<NextState<AppState>>| {
                            #[cfg(feature = "dev_networking_helper")]
                            #[cfg(feature = "dev_networking_helper")]
                            use rand::RngExt;

                            if name.value().into_iter().len() > 15 {
                                warn!("Client's name is too long.");
                                return;
                            }

                            let Ok(initial_message) = postcard::to_stdvec(
                                &multiplayer::NetworkTransmission::InitialConnectionMessage {
                                    name: name.value().to_string(),
                                    prefer_spectator: is_spectator.0,
                                    version_number: VERSION_NUMBER,
                                },
                            ) else {
                                warn!("Could not serialize the clients name.");
                                return;
                            };

                            #[cfg(not(feature = "dev_networking_helper"))]
                            let Ok(server_addr) = server_address.value().to_string().parse() else {
                                warn!("Invalid IP adress");
                                return;
                            };

                            #[cfg(feature = "dev_networking_helper")]
                            let server_addr = SERVER_ADDRESS.parse().unwrap();

                            #[cfg(not(feature = "dev_networking_helper"))]
                            let Ok(client_addr) = client_address
                                .value()
                                .to_string()
                                .parse::<std::net::SocketAddr>()
                            else {
                                warn!("Invalid client IP adress");
                                return;
                            };
                            #[cfg(feature = "dev_networking_helper")]
                            let client_addr =
                                (format!("127.0.0.1:{}", rand::rng().random_range(5001..9000)))
                                    .parse::<std::net::SocketAddr>()
                                    .unwrap();

                            let mut client =
                                bevy_renet::RenetClient::new(ConnectionConfig::default());

                            let time = std::time::SystemTime::now()
                                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                                .unwrap();

                            let authentication =
                                bevy_renet::netcode::ClientAuthentication::Unsecure {
                                    server_addr,
                                    client_id: rand::random::<u64>(),
                                    user_data: None,
                                    protocol_id: VERSION_NUMBER,
                                };

                            let socket = std::net::UdpSocket::bind(client_addr).unwrap();
                            let current_time = time;

                            let transport = bevy_renet::netcode::NetcodeClientTransport::new(
                                current_time,
                                authentication,
                                socket,
                            )
                            .unwrap();

                            commands.insert_resource(transport);

                            state.set(AppState::PreGameLobby);

                            client.0.send_message(
                                bevy_renet::renet::DefaultChannel::ReliableOrdered,
                                initial_message.into_boxed_slice(),
                            );

                            commands.insert_resource(client);
                        },
                    );
            }

            return_to_main_menu_button(
                &mut commands,
                background_node.entity(),
                Val::Percent(25.0),
                Val::Vh(7.0),
                TextFont::from_font_size(FontSize::Vh(2.0)),
            );
        }
    }
}
#[cfg(feature = "steam")]
#[derive(Debug, Component)]
struct FriendsPlayingContainer;

#[cfg(feature = "steam")]
#[derive(Debug, Resource)]
struct RefreshJoinableFriendsListTimer(Timer);

#[cfg(feature = "steam")]
fn update_joinable_players_for_client_joining_through_steam(
    container: Single<Entity, With<FriendsPlayingContainer>>,
    steam_info: NonSend<bevy_renet::steam::steamworks::Client>,
    mut timer: ResMut<RefreshJoinableFriendsListTimer>,
    client_prefers_spectator: Res<IsSpectator>,
    time: Res<Time>,
    mut commands: Commands,
) {
    timer.0.tick(time.delta());

    if !timer.0.is_finished() {
        return;
    }

    let client_prefers_spectator = client_prefers_spectator.0;

    commands.entity(container.entity()).despawn_children();

    for friend in steam_info
        .friends()
        .get_friends(bevy_renet::steam::steamworks::FriendFlags::IMMEDIATE)
    {
        use multiplayer::STEAM_APP_ID;

        let Some(game) = friend.game_played() else {
            continue;
        };
        if game.game.app_id().0 != STEAM_APP_ID {
            continue;
        }

        let friend_id = friend.id();

        commands
            .spawn((
                ChildOf(container.entity()),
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
                      steam_client: NonSend<bevy_renet::steam::steamworks::Client>,
                      mut state: ResMut<NextState<AppState>>| {
                    use bevy_renet::steam::SteamClientTransport;

                    let initial_message = postcard::to_stdvec(
                        &multiplayer::NetworkTransmission::InitialConnectionMessage {
                            name: steam_client.friends().name(),
                            prefer_spectator: client_prefers_spectator,
                            version_number: VERSION_NUMBER,
                        },
                    )
                    .unwrap();

                    let mut client = bevy_renet::RenetClient::new(ConnectionConfig::default());

                    #[cfg(debug_assertions)]
                    info!(
                        "This user {:?} is attempting to connect to {:?}",
                        steam_client.user().steam_id(),
                        friend_id
                    );

                    let transport =
                        SteamClientTransport::new(steam_client.clone(), &friend_id).unwrap();
                    commands.insert_resource(transport);

                    client.0.send_message(
                        bevy_renet::renet::DefaultChannel::ReliableOrdered,
                        initial_message.into_boxed_slice(),
                    );
                    #[cfg(debug_assertions)]
                    println!("Sent initial message to server!");

                    commands.insert_resource(client);
                    state.set(AppState::PreGameLobby);
                },
            );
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

fn render_pregame_if_single_device(
    background_node: Single<Entity, With<MenusBackgroundNode>>,
    mut destruction_info: Local<Option<(Entity, bool)>>,
    names: Query<&EditableText, With<SingleDeviceNameCollectionNode>>,
    mut commands: Commands,
) {
    let two_players_exist = {
        let mut total_players = 0;
        for text in names.iter() {
            total_players += text.value().chars().next().is_some() as u8;
            if total_players == 2 {
                break;
            }
        }
        total_players >= 2
    };

    if two_players_exist {
        if let Some((current_ui, is_button)) = *destruction_info {
            if is_button {
                return;
            } else {
                commands.entity(current_ui).despawn();
            }
        }

        *destruction_info = Some((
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
                        Text::new("Start Game"),
                        TextFont::from_font_size(BUTTON_TEXT_SIZE),
                    )],
                ))
                .observe(
                    |_: On<Pointer<Click>>,
                     mut commands: Commands,
                     mut asset_server: ResMut<AssetServer>,
                     board_size: Res<PresetBoardSizes>,
                     player_names: Query<&EditableText, With<SingleDeviceNameCollectionNode>>,
                     mut state: ResMut<NextState<AppState>>|
                     -> Result<(), BevyError> {
                        commands.insert_resource(IsSpectator(false));

                        let mut array_names = std::array::repeat::<
                            Option<String>,
                            { MAX_VISUAL_PLAYERS as usize },
                        >(None);

                        player_names
                            .iter()
                            .filter_map(|text| {
                                if text.value() != "" {
                                    Some(text.value().to_string())
                                } else {
                                    None
                                }
                            })
                            .take(MAX_VISUAL_PLAYERS as usize)
                            .enumerate()
                            .for_each(|(i, name)| array_names[i] = Some(name));

                        create_board(
                            &mut commands,
                            &mut asset_server,
                            BoardSetupInstructions {
                                board_size: *board_size,
                                player_names: array_names,
                                you_are_player: Some(0),
                                random_features: RandomBoardFeatures::new(*board_size),
                            },
                        )?;

                        state.set(AppState::InGame);

                        Ok(())
                    },
                )
                .id(),
            true,
        ));
    } else {
        if let Some((current_ui, is_button)) = *destruction_info {
            if !is_button {
                return;
            } else {
                commands.entity(current_ui).despawn();
            }
        }

        *destruction_info = Some((
            commands
                .spawn((
                    ChildOf(background_node.entity()),
                    Text::new("Register at least two players to start the game."),
                    TextFont::from_font_size(BUTTON_TEXT_SIZE),
                ))
                .id(),
            false,
        ))
    }

    // if two_players_exist && destruction_info.1 {
    //     if let Some(ent) = destruction_info.0 {
    //         commands.entity(ent).despawn();
    //     }

    //     destruction_info.1 = false;

    //     destruction_info.0 = commands
    //         .spawn((
    //             ChildOf(background_node.entity()),
    //             Node {
    //                 width: Val::Percent(60.0),
    //                 height: BUTTON_HEIGHT,
    //                 justify_content: JustifyContent::Center,
    //                 align_items: AlignItems::Center,
    //                 border: UiRect::all(UNIVERSAL_BORDER_WIDTH),
    //                 border_radius: BorderRadius::all(Val::Px(6.0)),
    //                 ..default()
    //             },
    //             ui_panels::hoverable_elements::create_hoverable_ui_bundle(
    //                 BorderColor::all(SLATE_800),
    //                 BackgroundColor(SLATE_700.into()),
    //                 BorderColor::all(SLATE_500),
    //                 BackgroundColor(SLATE_600.into()),
    //             ),
    //             children![(
    //                 Text::new("Start Server"),
    //                 TextFont::from_font_size(BUTTON_TEXT_SIZE),
    //             )],
    //         ))
    //         .id();
    // }
}

fn render_pregame_if_server(
    mut commands: Commands,
    host_prefers_spectator: Res<IsSpectator>,
    users_of_server: Res<UsersOfServer>,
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

    let mut player_count = 0;

    if host_prefers_spectator.0 {
        commands.spawn((
            ChildOf(spectator_name_displaybox),
            Text::new(users_of_server.host_name()),
        ));
    } else {
        commands.spawn((
            ChildOf(player_name_displaybox),
            Text::new(users_of_server.host_name()),
        ));
        player_count += 1;
    }

    for crate::multiplayer::FullyConnectedClient {
        data: UserData {
            name,
            prefer_spectator,
        },
        ..
    } in users_of_server.clients()
    {
        commands.spawn((
            ChildOf(if *prefer_spectator {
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
            .observe(multiplayer::hp_start_game::<Pointer<Click>>);
    } else {
        commands.spawn((
            ChildOf(background_node.entity()),
            Text::new("Register at least two players to start the game."),
            TextFont::from_font_size(BUTTON_TEXT_SIZE),
        ));
    }

    return_to_main_menu_button(
        &mut commands,
        background_node.entity(),
        Val::Percent(25.0),
        Val::Vh(7.0),
        TextFont::from_font_size(FontSize::Vh(2.0)),
    );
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

    return_to_main_menu_button(
        &mut commands,
        background_node.entity(),
        Val::Percent(25.0),
        Val::Vh(7.0),
        TextFont::from_font_size(FontSize::Vh(2.0)),
    );
}

fn client_notify_connection_success(
    _: On<multiplayer::DeviceWelcomedByServer>,
    mut commands: Commands,
    background_node: Single<Entity, With<MenusBackgroundNode>>,
) {
    commands.entity(background_node.entity()).despawn_children();

    commands.spawn((
        ChildOf(background_node.entity()),
        Text::new("Connected. Waiting for host to start the game."),
        TextFont::from_font_size(HEADER_SIZE),
    ));

    return_to_main_menu_button(
        &mut commands,
        background_node.entity(),
        Val::Percent(25.0),
        Val::Vh(7.0),
        TextFont::from_font_size(FontSize::Vh(2.0)),
    );
}

impl ClickThroughSelector for IsSpectator {
    fn next_option(&mut self) {
        self.0 = !self.0;
    }

    fn previous_option(&mut self) {
        self.0 = !self.0;
    }

    fn display_text(&self) -> String {
        match self.0 {
            true => "Spectator",
            false => "Prefer to play",
        }
        .into()
    }
}
