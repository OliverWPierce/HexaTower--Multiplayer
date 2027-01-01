use bevy::{
    color::palettes::tailwind::{self, SLATE_500, SLATE_600, SLATE_700, SLATE_800},
    prelude::*,
};
use core_game_logic::{
    forensic_action_descriptions::ForensicDescribe,
    players::{PlayerData, PlayerId},
    requests::ActionEffect,
};

use crate::{
    AppState, OperatingPlayer,
    functional_assets::{PlayerNames, VisCardDirectory, VisMarketDirectory},
    inputs_interface::{EffectToDisplay, EffectsQueue, NextEffectStartsIn},
    multiplayer::{IsSpectator, MultiplayerNetworkingMode, TryEndTurn, sd_forfeit},
    ui_panels::{
        self, RightPanelLower, RightPanelUpper, UNIVERSAL_BACKGROUND, UNIVERSAL_BORDER,
        add_description, spawn_basic_ui_layout,
    },
    vis_pieces::visual_piece_archetypes_storage::VisualPieceArchetypeDirectory,
};

pub struct Cam3dOverlayPlugin;

impl Plugin for Cam3dOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::InGame),
            (
                spawn_effects_caption_and_turn_viewer,
                spawn_leave_game_button,
            )
                .after(spawn_basic_ui_layout),
        );

        app.add_systems(
            Update,
            animate_progress_bar.run_if(resource_exists_and_changed::<NextEffectStartsIn>),
        );

        app.add_systems(
            Update,
            animate_remaining_effects_counter.run_if(resource_exists_and_changed::<EffectsQueue>),
        );

        app.add_systems(
            Update,
            spawn_end_turn_button.run_if(resource_exists_and_changed::<EffectToDisplay>),
        );

        app.add_systems(
            Update,
            (describe_effects, update_life_state)
                .distributive_run_if(resource_changed_or_removed::<EffectToDisplay>),
        );
    }
}

const BORDER_WITDH: Val = Val::Px(3.0);

fn spawn_effects_caption_and_turn_viewer(
    mut commands: Commands,
    parent: Single<Entity, With<RightPanelUpper>>,
    player_names: Res<PlayerNames>,
    player_colors: Res<PlayerData<Color>>,
    is_spectator: Res<IsSpectator>,
) {
    //effect captions
    {
        let overall_panel = commands
            .spawn((
                Node {
                    width: Val::Percent(30.0),
                    height: Val::Vh(11.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(parent.entity()),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: false,
                },
            ))
            .id();

        let container_for_description_block_and_count = commands
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Vh(8.0),
                    ..default()
                },
                ChildOf(overall_panel),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: false,
                },
            ))
            .id();

        let parent_for_description_image_and_progress_bar = commands
            .spawn((
                Node {
                    width: Val::Percent(85.0),
                    height: Val::Percent(100.0),
                    border: UiRect::all(BORDER_WITDH),
                    flex_direction: FlexDirection::ColumnReverse,
                    ..default()
                },
                ChildOf(container_for_description_block_and_count),
                BackgroundColor(UNIVERSAL_BACKGROUND),
                BorderColor::all(UNIVERSAL_BORDER),
            ))
            .id();

        // progress bar
        commands.spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(7.0),
                ..default()
            },
            ChildOf(parent_for_description_image_and_progress_bar),
            BackgroundColor(tailwind::TEAL_700.into()),
            ProgressBar,
        ));

        // description and image
        commands.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_grow: 2.0,

                ..default()
            },
            ChildOf(parent_for_description_image_and_progress_bar),
            BackgroundColor(UNIVERSAL_BACKGROUND),
            children![
                (
                    Node {
                        height: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        align_content: AlignContent::Center,
                        ..default()
                    },
                    children![(Text::default(), EffectDescription)]
                ),
                (
                    Node {
                        height: Val::Percent(100.0),
                        aspect_ratio: Some(1.0),
                        justify_content: JustifyContent::Center,
                        align_content: AlignContent::Center,
                        ..default()
                    },
                    ImageNode::default(),
                    EffectImage,
                )
            ],
        ));

        //counter
        commands.spawn((
            Node {
                width: Val::Percent(15.0),
                height: Val::Percent(50.0),
                justify_content: JustifyContent::Center,
                align_content: AlignContent::Center,
                border: UiRect::all(BORDER_WITDH),
                border_radius: BorderRadius::bottom_right(Val::Percent(100.0)),
                ..default()
            },
            BackgroundColor(UNIVERSAL_BACKGROUND),
            BorderColor::all(UNIVERSAL_BORDER),
            ChildOf(container_for_description_block_and_count),
            children![(Text::new("0"), RemainingEffectsCounter)],
        ));

        // speed clickthrough
        commands.spawn((
            Node {
                width: Val::Percent(60.0),
                height: Val::Vh(3.0),
                border: UiRect::all(BORDER_WITDH),
                ..default()
            },
            BackgroundColor(UNIVERSAL_BACKGROUND),
            BorderColor::all(UNIVERSAL_BORDER),
            ChildOf(overall_panel),
        ));
    }

    //active player and spectator info
    {
        let overall_panel = commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                ChildOf(parent.entity()),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: false,
                },
            ))
            .id();

        let player_boxes_container = commands
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::End,
                    border: UiRect::all(BORDER_WITDH),
                    border_radius: BorderRadius::bottom_left(Val::Percent(100.0)),
                    ..default()
                },
                BackgroundColor(UNIVERSAL_BACKGROUND),
                BorderColor::all(UNIVERSAL_BORDER),
                ChildOf(overall_panel),
            ))
            .id();

        commands.spawn((
            Node {
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Percent(10.0)),
                padding: UiRect::all(Val::Px(3.0)),
                border: UiRect::all(Val::Px(4.0)),
                ..default()
            },
            ChildOf(player_boxes_container),
            children![(
                Text::new(if is_spectator.0 {
                    "Spectating Active Player"
                } else {
                    "Authority: Player"
                }),
                TextFont::from_font_size(FontSize::Vh(2.0))
            ),],
        ));

        for ((id, name), color) in player_names
            .list()
            .iter()
            .enumerate()
            .zip(player_colors.list())
        {
            commands.spawn((
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(Val::Percent(10.0)),
                    padding: UiRect::all(Val::Px(3.0)),
                    border: UiRect::all(Val::Px(4.0)),
                    ..default()
                },
                ChildOf(player_boxes_container),
                BackgroundColor(color.with_luminance(PLAYER_BOX_BACKGROUND_VALUE_ALIVE)),
                BorderColor::all(color.with_luminance(PLAYER_BOX_BORDER_VALUE_ALIVE)),
                PlayerStateDisplay(player_names.make_id(id as u8).unwrap()),
                children![(Text::new(name), TextFont::from_font_size(FontSize::Vh(2.0)))],
            ));
        }
    }
}

#[derive(Debug, Component)]
struct PlayerStateDisplay(PlayerId);

#[derive(Debug, Component)]
struct ProgressBar;

#[derive(Debug, Component)]
struct EffectDescription;

#[derive(Debug, Component)]
struct EffectImage;

#[derive(Debug, Component)]
struct RemainingEffectsCounter;

const PLAYER_BOX_BORDER_VALUE_DEAD: f32 = 0.1;
const PLAYER_BOX_BORDER_VALUE_ALIVE: f32 = 0.3;
const PLAYER_BOX_BACKGROUND_VALUE_DEAD: f32 = 0.2;
const PLAYER_BOX_BACKGROUND_VALUE_ALIVE: f32 = 0.5;

fn update_life_state(
    effect: If<Res<EffectToDisplay>>,
    mut player_boxes: Query<(&mut BorderColor, &mut BackgroundColor, &PlayerStateDisplay)>,
    mut player_whose_box_needs_reverting: Local<Option<PlayerId>>,
) {
    match effect.0.0 {
        ActionEffect::PlayerDied(player) => {
            if let Some(vis_active_player) = *player_whose_box_needs_reverting
                && vis_active_player == player
            {
                *player_whose_box_needs_reverting = None;
            }

            if let Some((mut border, mut background, _)) =
                player_boxes.iter_mut().find(|(_, _, id)| id.0 == player)
            {
                border.set_all(background.0.with_luminance(PLAYER_BOX_BORDER_VALUE_DEAD));
                background.0 = background
                    .0
                    .with_luminance(PLAYER_BOX_BACKGROUND_VALUE_DEAD);
            }
        }
        ActionEffect::BeganTurn(new_player) => {
            if let Some(player_whose_box_to_revert) = *player_whose_box_needs_reverting {
                if new_player == player_whose_box_to_revert {
                    return;
                } else {
                    if let Some((mut border, background, _)) = player_boxes
                        .iter_mut()
                        .find(|(_, _, id)| id.0 == player_whose_box_to_revert)
                    {
                        border.set_all(background.0.with_luminance(PLAYER_BOX_BORDER_VALUE_ALIVE));
                    }
                }
            }

            if let Some((mut border, background, _)) = player_boxes
                .iter_mut()
                .find(|(_, _, id)| id.0 == new_player)
            {
                border.set_all(background.0.with_luminance(0.9).with_saturation(0.2));
            }

            *player_whose_box_needs_reverting = Some(new_player);
        }
        _ => (),
    }
}

fn animate_progress_bar(
    mut width: Single<&mut Node, With<ProgressBar>>,
    remaining_time: Res<NextEffectStartsIn>,
) {
    width.width = Val::Percent(
        100.0
            - 100.0 * (remaining_time.0.elapsed_secs() / remaining_time.0.duration().as_secs_f32()),
    );
}

fn animate_remaining_effects_counter(
    mut text: Single<&mut Text, With<RemainingEffectsCounter>>,
    queue: Res<EffectsQueue>,
) {
    text.0 = format!("{}", { queue.len() });
}

fn describe_effects(
    parent: Single<Entity, With<EffectDescription>>,
    effect: Option<Res<EffectToDisplay>>,
    mut commands: Commands,
    visual_cards: Res<VisCardDirectory>,
    vis_markets: Res<VisMarketDirectory>,
    vis_pieces: Res<VisualPieceArchetypeDirectory>,
    operating_player: Res<OperatingPlayer>,
    player_names: Res<PlayerNames>,
) -> Result<(), BevyError> {
    commands.entity(parent.entity()).despawn_children();

    if let Some(effect) = effect {
        add_description(
            parent.entity(),
            &effect.0.forensic_description(),
            &mut commands,
            FontSize::Vh(1.6),
            &visual_cards,
            &vis_markets,
            &vis_pieces,
            &operating_player,
            &player_names,
        )?;
    }

    Ok(())
}

#[derive(Debug, Component)]
struct EndTurnDisplay;

fn spawn_leave_game_button(
    mut commands: Commands,
    parent_panel: Single<Entity, With<RightPanelLower>>,
    multiplayer_mode: Res<MultiplayerNetworkingMode>,
) {
    if *multiplayer_mode != MultiplayerNetworkingMode::SingleDevice {
        commands
            .spawn((
                Node {
                    width: Val::Percent(30.0),
                    height: Val::Vh(11.0),
                    border: UiRect::all(BORDER_WITDH),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::top_right(Val::Percent(100.0)),
                    ..default()
                },
                ChildOf(parent_panel.entity()),
                BackgroundColor(UNIVERSAL_BACKGROUND),
                BorderColor::all(UNIVERSAL_BORDER),
                children![(
                    Text::from(match *multiplayer_mode {
                        MultiplayerNetworkingMode::Client => "Leave game",
                        _ => "End game.",
                    }),
                    TextFont::from_font_size(FontSize::Vh(2.0)),
                )],
            ))
            .observe(
                |_: On<Pointer<Click>>, mut state: ResMut<NextState<AppState>>| -> () {
                    state.set(AppState::MainMenu);
                },
            );
    } else {
        let round_panel = commands
            .spawn((
                Node {
                    width: Val::Percent(30.0),
                    height: Val::Vh(11.0),
                    border: UiRect::all(BORDER_WITDH),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::top_right(Val::Percent(100.0)),
                    ..default()
                },
                ChildOf(parent_panel.entity()),
                BackgroundColor(UNIVERSAL_BACKGROUND),
                BorderColor::all(UNIVERSAL_BORDER),
            ))
            .id();

        commands
            .spawn((
                ChildOf(round_panel),
                Node {
                    width: Val::Percent(60.0),
                    height: Val::Percent(40.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                    BorderColor::all(SLATE_800),
                    BackgroundColor(SLATE_700.into()),
                    BorderColor::all(SLATE_500),
                    BackgroundColor(SLATE_600.into()),
                ),
                children![(
                    Text::new("End Game"),
                    TextFont::from_font_size(FontSize::Vh(2.0)),
                )],
            ))
            .observe(
                |_: On<Pointer<Click>>, mut state: ResMut<NextState<AppState>>| {
                    state.set(AppState::MainMenu);
                },
            );

        commands
            .spawn((
                ChildOf(round_panel),
                Node {
                    width: Val::Percent(60.0),
                    height: Val::Percent(40.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                    BorderColor::all(SLATE_800),
                    BackgroundColor(SLATE_700.into()),
                    BorderColor::all(SLATE_500),
                    BackgroundColor(SLATE_600.into()),
                ),
                children![(
                    Text::new("Forfeit"),
                    TextFont::from_font_size(FontSize::Vh(2.0)),
                )],
            ))
            .observe(sd_forfeit::<Pointer<Click>>);
    }
}

fn spawn_end_turn_button(
    mut commands: Commands,
    parent_panel: Single<Entity, With<RightPanelLower>>,
    is_spectator: Res<IsSpectator>,
    operating_player: Res<OperatingPlayer>,
    mut button_to_destroy: Local<Option<Entity>>,
    effect: Res<EffectToDisplay>,
) {
    if is_spectator.0 {
        return;
    }

    if let ActionEffect::BeganTurn(new_player) = effect.0
        && operating_player.0 == new_player
    {
        *button_to_destroy = Some(
            commands
                .spawn((
                    Node {
                        width: Val::Percent(30.0),
                        height: Val::Vh(11.0),
                        flex_direction: FlexDirection::Column,
                        border: UiRect::all(BORDER_WITDH),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        border_radius: BorderRadius::top_left(Val::Percent(100.0)),
                        ..default()
                    },
                    ChildOf(parent_panel.entity()),
                    ui_panels::hoverable_elements::create_hoverable_ui_bundle(
                        BorderColor::all(SLATE_800),
                        BackgroundColor(SLATE_700.into()),
                        BorderColor::all(SLATE_500),
                        BackgroundColor(SLATE_600.into()),
                    ),
                    EndTurnDisplay,
                    children![(Text::from("End Turn"), EndTurnDisplay)],
                ))
                .observe(|_: On<Pointer<Click>>, mut commands: Commands| -> () {
                    commands.trigger(TryEndTurn);
                })
                .id(),
        );
        return;
    }

    if let ActionEffect::EndedTurn(..) = effect.0 // we don't check who the exiting player is, because the end turn always arrives before the begin turn.
        && let Some(old_button) = *button_to_destroy
    {
        commands.entity(old_button).despawn();
        *button_to_destroy = None;
    }

    if let ActionEffect::GameOver { .. } = effect.0
        && let Some(old_button) = *button_to_destroy
    {
        commands.entity(old_button).despawn();
        *button_to_destroy = None;
    }
}
