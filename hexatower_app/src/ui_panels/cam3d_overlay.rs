use bevy::{color::palettes::tailwind, prelude::*};
use core_game_logic::{
    forensic_action_descriptions::ForensicDescribe,
    players::{ActivePlayer, PlayerData, PlayerId},
    requests::ActionEffect,
};

use crate::{
    AppState, OperatingPlayer,
    functional_assets::{LogicalWorld, PlayerNames, VisCardDirectory, VisMarketDirectory},
    inputs_interface::{EffectToDisplay, EffectsQueue, NextEffectStartsIn},
    multiplayer::TryEndTurn,
    ui_panels::{
        RightPanelLower, RightPanelUpper, UNIVERSAL_BACKGROUND, UNIVERSAL_BORDER, add_description,
        spawn_basic_ui_layout,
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
                spawn_end_turn_and_leave_game_buttons,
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
            (describe_effects, edit_began_turn_text, update_life_state)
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
                    width: Val::Percent(60.0),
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

        let player_boxes_container = commands
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(50.0),
                    flex_direction: FlexDirection::Row,
                    align_content: AlignContent::Center,
                    justify_content: JustifyContent::End,
                    border: UiRect::all(BORDER_WITDH),
                    border_radius: BorderRadius::bottom_left(Val::Percent(100.0)),
                    ..default()
                },
                BackgroundColor(UNIVERSAL_BACKGROUND),
                BorderColor::all(UNIVERSAL_BORDER),
                ChildOf(overall_panel),
            ))
            .id();

        for ((id, name), color) in player_names
            .list()
            .iter()
            .enumerate()
            .zip(player_colors.list())
        {
            commands.spawn((
                Node {
                    height: Val::Percent(100.0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(Val::Percent(10.0)),
                    padding: UiRect::left(Val::Px(3.0)).with_right(Val::Px(3.0)),
                    border: UiRect::all(Val::Px(4.0)),
                    ..default()
                },
                ChildOf(player_boxes_container),
                BackgroundColor(color.with_luminance(PLAYER_BOX_BACKGROUND_VALUE_ALIVE)),
                BorderColor::all(color.with_luminance(PLAYER_BOX_BORDER_VALUE_ALIVE)),
                PlayerStateDisplay(player_names.make_id(id as u8).unwrap()),
                children![(
                    Text::new(name),
                    TextFont::from_font_size(FontSize::Vh(1.0)),
                    PlayerStateDisplay(player_names.make_id(id as u8).unwrap()),
                    // TextColor(color.with_luminance(PLAYER_BOX_TEXT_VALUE_ALIVE))
                )],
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
const PLAYER_BOX_TEXT_VALUE_DEAD: f32 = 0.6;
const PLAYER_BOX_TEXT_VALUE_ALIVE: f32 = 0.9;

fn update_life_state(
    effect: If<Res<EffectToDisplay>>,
    mut player_boxes: Query<(&mut BorderColor, &mut BackgroundColor, &PlayerStateDisplay)>,
    mut player_names: Query<(&mut TextColor, &PlayerStateDisplay)>,
    mut previous_active: Local<Option<PlayerId>>,
) {
    const BORDER_SATURATION_DIVISOR: f32 = 3.0;

    match effect.0.0 {
        ActionEffect::PlayerDied(player) => {
            info!("Updating player died box!");

            let mut needs_saturation_adjustment = false;

            if let Some(prev_player) = *previous_active
                && prev_player == player
            {
                *previous_active = None;
                needs_saturation_adjustment = true;
            }

            if let Some((mut border, mut background, _)) =
                player_boxes.iter_mut().find(|(_, _, id)| id.0 == player)
            {
                let saturation_adjusted_color = if needs_saturation_adjustment {
                    border
                        .left
                        .with_saturation(border.left.saturation() * BORDER_SATURATION_DIVISOR)
                } else {
                    border.left
                };
                border.set_all(
                    saturation_adjusted_color.with_luminance(PLAYER_BOX_BORDER_VALUE_DEAD),
                );
                background.0 =
                    saturation_adjusted_color.with_luminance(PLAYER_BOX_BACKGROUND_VALUE_DEAD);
            } else {
                #[cfg(debug_assertions)]
                error!(
                    "Could not find a life-state ui box to represent player {:?}",
                    player
                );
            }

            if let Some((mut text_color, _)) =
                player_names.iter_mut().find(|(_, id)| id.0 == player)
            {
                text_color.0 = text_color.0.with_luminance(PLAYER_BOX_TEXT_VALUE_DEAD);
            } else {
                #[cfg(debug_assertions)]
                error!(
                    "Could not find TextColor within a life-state ui box to represent player {:?}",
                    player
                );
            }
        }
        ActionEffect::BeganTurn(new_player) => {
            info!("Updating player end turn box!");
            if let Some(prev_player) = *previous_active {
                if prev_player == new_player {
                    return;
                }

                if let Some((mut border, mut background, _)) = player_boxes
                    .iter_mut()
                    .find(|(_, _, id)| id.0 == prev_player)
                {
                    let saturation_corrected_color = border
                        .left
                        .with_saturation(border.left.saturation() * BORDER_SATURATION_DIVISOR);
                    border.set_all(
                        saturation_corrected_color.with_luminance(PLAYER_BOX_BORDER_VALUE_ALIVE),
                    );
                    background.0 = saturation_corrected_color
                        .with_luminance(PLAYER_BOX_BACKGROUND_VALUE_ALIVE);
                } else {
                    #[cfg(debug_assertions)]
                    error!(
                        "Could not find a life-state ui box to represent player {:?}",
                        prev_player
                    );
                }

                if let Some((mut text_color, _)) =
                    player_names.iter_mut().find(|(_, id)| id.0 == prev_player)
                {
                    text_color.0 = text_color.0.with_luminance(PLAYER_BOX_TEXT_VALUE_ALIVE);
                } else {
                    #[cfg(debug_assertions)]
                    error!(
                        "Could not find TextColor within a life-state ui box to represent player {:?}",
                        prev_player
                    );
                }
            }

            if let Some((mut border, mut background, _)) = player_boxes
                .iter_mut()
                .find(|(_, _, id)| id.0 == new_player)
            {
                let border_color = border
                    .left
                    .with_luminance(0.95)
                    .with_saturation(border.left.saturation() / BORDER_SATURATION_DIVISOR);
                border.set_all(border_color);
                background.0 = background
                    .0
                    .with_luminance(PLAYER_BOX_BACKGROUND_VALUE_ALIVE);
            } else {
                #[cfg(debug_assertions)]
                error!(
                    "Could not find a life-state ui box to represent player {:?}",
                    new_player
                );
            }

            if let Some((mut text_color, _)) =
                player_names.iter_mut().find(|(_, id)| id.0 == new_player)
            {
                text_color.0 = text_color.0.with_luminance(PLAYER_BOX_TEXT_VALUE_ALIVE);
            } else {
                #[cfg(debug_assertions)]
                error!(
                    "Could not find TextColor within a life-state ui box to represent player {:?}",
                    new_player
                );
            }

            *previous_active = Some(new_player);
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

fn spawn_end_turn_and_leave_game_buttons(
    mut commands: Commands,
    mid_panel: Single<Entity, With<RightPanelLower>>,
) {
    commands
        .spawn((
            Node {
                width: Val::Percent(30.0),
                height: Val::Vh(11.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(BORDER_WITDH),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::top_right(Val::Percent(100.0)),
                ..default()
            },
            ChildOf(mid_panel.entity()),
            BackgroundColor(UNIVERSAL_BACKGROUND),
            BorderColor::all(UNIVERSAL_BORDER),
            EndTurnDisplay,
            children![(Text::from("..."), EndTurnDisplay)],
        ))
        .observe(|_: On<Pointer<Click>>, mut commands: Commands| -> () {
            commands.trigger(TryEndTurn);
        });
    commands
        .spawn((
            Node {
                width: Val::Percent(30.0),
                height: Val::Vh(11.0),
                border: UiRect::all(BORDER_WITDH),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::top_left(Val::Percent(100.0)),
                ..default()
            },
            ChildOf(mid_panel.entity()),
            BackgroundColor(UNIVERSAL_BACKGROUND),
            BorderColor::all(UNIVERSAL_BORDER),
            children![(Text::from("Leave Game"), EndTurnDisplay)],
        ))
        .observe(
            |_: On<Pointer<Click>>, mut state: ResMut<NextState<AppState>>| -> () {
                state.set(AppState::MainMenu);
            },
        );
}

fn edit_began_turn_text(
    mut text: Single<&mut Text, With<EndTurnDisplay>>,
    player_names: Res<PlayerNames>,
    operating_player: Res<OperatingPlayer>,
    effect: Option<Res<EffectToDisplay>>,
    logical_world: Res<LogicalWorld>,
) {
    if let Some(effect) = effect {
        if let ActionEffect::EndedTurn(_) = effect.0 {
            let active_player = logical_world.0.resource::<ActivePlayer>().0;

            if active_player == operating_player.0 {
                text.0 = String::from("End Turn!");
            } else {
                text.0 = format!("Siwitching to {}'s turn.", player_names.get(active_player));
            }
        } else if let ActionEffect::BeganTurn(_) = effect.0 {
            let active_player = logical_world.0.resource::<ActivePlayer>().0;

            if active_player == operating_player.0 {
                text.0 = String::from("End Turn!");
            } else {
                text.0 = format!("It is {}'s turn.", player_names.get(active_player));
            }
        }
    }
}
