use bevy::prelude::*;
use core_game_logic::{
    requests::ActionEffect,
    tile_mapping::{HexVector2d, TileId},
};

use crate::{
    AppState,
    functional_assets::VisMarketDirectory,
    inputs_interface::EffectToDisplay,
    vis_effect_reactions::{AnimatedProperty, AnimatedPropertyInterval, AnimatedScale},
};

pub struct VisMarketsPlugin;

impl Plugin for VisMarketsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, spin_markets.run_if(in_state(AppState::InGame)));

        app.add_systems(
            Update,
            add_markets.run_if(resource_exists_and_changed::<EffectToDisplay>),
        );
    }
}

#[derive(Debug, Component)]
pub struct VisMarketOccupies(pub TileId);

fn spin_markets(
    mut models_to_spin: Query<&mut Transform, With<VisMarketOccupies>>,
    delta_time: Res<Time>,
) {
    const SPEED: f32 = 0.17;

    for mut transform in models_to_spin.iter_mut() {
        transform.rotate_y(SPEED * delta_time.delta_secs());
    }
}

fn add_markets(
    effect: Res<EffectToDisplay>,
    mut commands: Commands,
    visual_details: Res<VisMarketDirectory>,
) -> Result<(), BevyError> {
    let ActionEffect::SpawnedNewMarket { tile, market } = effect.0 else {
        return Ok(());
    };

    const SCALE_IN_DUR: f32 = 1.0;

    commands.spawn((
        Transform::from_translation(Vec3::from(HexVector2d::from(tile))).with_scale(Vec3::ZERO),
        VisMarketOccupies(tile),
        WorldAssetRoot(visual_details.get_market(market)?.model.clone()),
        AnimatedScale(
            AnimatedProperty::new_seamless(
                Vec3::ZERO,
                [AnimatedPropertyInterval {
                    next_value: Vec3::ONE,
                    duration: SCALE_IN_DUR,
                    mode: EaseFunction::BackOut,
                }]
                .into(),
                0.0,
            ),
            false,
        ),
        DespawnOnEnter(AppState::MainMenu),
    ));

    Ok(())
}
