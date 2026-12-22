use std::{collections::VecDeque, f32, time::Duration};

use bevy::prelude::*;
use core_game_logic::requests::{ActionEffect, ChangeLog};
pub use loaded_action_invariance::*;

use crate::{
    AppState,
    multiplayer::{BoardSetupInstructions, GameplayTransmission},
};

pub struct InputInterfacePlugin;

impl Plugin for InputInterfacePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (maybe_display_effect, cancel_order).run_if(in_state(AppState::InGame)),
        );
    }
}

#[derive(Debug, Resource)]
pub struct RequestLog {
    starting_state: BoardSetupInstructions,
    changes: Vec<GameplayTransmission>,
}

impl RequestLog {
    #[inline]
    pub fn new(start_state: BoardSetupInstructions) -> Self {
        RequestLog {
            starting_state: start_state,
            changes: Vec::new(),
        }
    }

    #[inline]
    pub fn write(&mut self, gameplay_transmission: GameplayTransmission) {
        self.changes.push(gameplay_transmission);
    }

    #[inline]
    pub fn slice(&self) -> &[GameplayTransmission] {
        &self.changes
    }

    #[inline]
    pub fn starting_state(&self) -> &BoardSetupInstructions {
        &self.starting_state
    }
}

mod loaded_action_invariance {
    use bevy::prelude::Resource;
    use core_game_logic::{
        markets::SlotInMarket,
        orders::OrderFunction,
        players::InventoryIndex,
        requests::{ActionProcessCache, RequestType},
        tile_mapping::TileId,
    };
    use thiserror::Error;

    use crate::functional_assets::LogicalWorld;

    #[derive(Debug, Resource, Default)]
    pub struct ActionInputManager {
        active_tile: Option<TileId>,
        loaded_action: Option<FrontendAction>,
    }

    #[derive(Debug, Error)]
    pub enum LoadActionError {
        #[error("The action requires a tile to be active.")]
        ActiveTileMissing,
    }

    #[derive(Debug)]
    pub enum FrontendAction {
        UseCard {
            index: InventoryIndex,
            cache: ActionProcessCache,
        },
        UseOrder {
            index_of_order_on_active_piece: u8,
            cache: ActionProcessCache,
        },
        PurchaseCard {
            slot: SlotInMarket,
        },
    }

    impl ActionInputManager {
        pub fn active_tile(&self) -> Option<TileId> {
            self.active_tile
        }

        pub fn process_cache(&self) -> Option<&ActionProcessCache> {
            self.loaded_action()?;

            match self.loaded_action.as_ref().unwrap() {
                FrontendAction::UseCard { cache, .. } => Some(cache),
                FrontendAction::UseOrder { cache, .. } => Some(cache),
                FrontendAction::PurchaseCard { .. } => None,
            }
        }

        pub fn process_cache_mut(&mut self) -> Option<&mut ActionProcessCache> {
            if let Some(action) = &mut self.loaded_action {
                match action {
                    FrontendAction::UseCard { cache, .. } => Some(cache),
                    FrontendAction::UseOrder { cache, .. } => Some(cache),
                    FrontendAction::PurchaseCard { .. } => None,
                }
            } else {
                None
            }
        }

        pub fn try_load_action(
            &mut self,
            action: Option<FrontendAction>,
        ) -> Result<(), LoadActionError> {
            if let Some(action) = action {
                match &action {
                    FrontendAction::UseCard { .. } => {
                        self.loaded_action = Some(action);
                    }
                    _ => {
                        if self.active_tile.is_none() {
                            return Err(LoadActionError::ActiveTileMissing);
                        }

                        self.loaded_action = Some(action);
                    }
                }
            } else {
                self.loaded_action = None;
            }

            Ok(())
        }
        #[inline]
        pub fn try_load_order(
            &mut self,
            index_in_piece: u8,
            functionality: &OrderFunction,
            logical_world: &LogicalWorld,
        ) -> anyhow::Result<()> {
            if self.active_tile().is_none() {
                Err(LoadActionError::ActiveTileMissing)?;
            }

            self.loaded_action = Some(FrontendAction::UseOrder {
                index_of_order_on_active_piece: index_in_piece,
                cache: functionality.action_cache(self.active_tile.unwrap(), &logical_world.0)?,
            });

            Ok(())
        }

        #[inline]
        pub fn set_active_tile(&mut self, tile: Option<TileId>) {
            self.active_tile = tile;

            if self.loaded_action.is_none() {
                return;
            }

            match self.loaded_action.as_ref().unwrap() {
                FrontendAction::UseCard { .. } => (),
                _ => self.loaded_action = None,
            }
        }
        #[inline]
        pub fn loaded_action(&self) -> Option<&FrontendAction> {
            self.loaded_action.as_ref()
        }

        #[inline]
        pub fn clear_action(&mut self) {
            self.loaded_action = None;
        }
    }

    impl From<&ActionInputManager> for Option<RequestType> {
        fn from(manager: &ActionInputManager) -> Self {
            {
                let Some(action) = &manager.loaded_action else {
                    return None;
                };

                Some(match action {
                    FrontendAction::UseCard { index, cache } => RequestType::UseCard {
                        inventory_index: *index,
                        input: match cache {
                            ActionProcessCache::TileAction(tile_action_process_cache) => {
                                core_game_logic::requests::InputData::SelectedTiles(
                                    tile_action_process_cache.selected_tiles().into(),
                                )
                            }
                            ActionProcessCache::Ex1 => todo!(),
                        },
                    },
                    FrontendAction::UseOrder {
                        index_of_order_on_active_piece,
                        cache,
                    } => RequestType::UseOrder {
                        tile: manager.active_tile().unwrap(),
                        index_of_order: *index_of_order_on_active_piece,
                        input: match cache {
                            ActionProcessCache::TileAction(tile_action_process_cache) => {
                                core_game_logic::requests::InputData::SelectedTiles(
                                    tile_action_process_cache.selected_tiles().into(),
                                )
                            }
                            ActionProcessCache::Ex1 => todo!(),
                        },
                    },
                    FrontendAction::PurchaseCard { slot } => RequestType::PurchaseCard {
                        market_tile: manager.active_tile().unwrap(),
                        slot_in_market: *slot,
                    },
                })
            }
        }
    }
}

#[derive(Debug, Resource, Default)]
pub struct EffectsQueue(VecDeque<ActionEffect>);
impl EffectsQueue {
    #[inline]
    pub fn new(log: ChangeLog) -> Self {
        Self(VecDeque::from(log.inner()))
    }
    #[inline]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    #[inline]
    pub fn append(&mut self, log: ChangeLog) {
        self.0.append(&mut VecDeque::from(log.inner()));
    }
}

#[derive(Debug, Resource)]
pub struct EffectToDisplay(pub ActionEffect);
#[derive(Debug, Resource)]
pub struct NextEffectStartsIn(pub Timer);

fn maybe_display_effect(
    mut commands: Commands,
    mut timer: ResMut<NextEffectStartsIn>,
    mut effects_queue: ResMut<EffectsQueue>,
    mut state: ResMut<NextState<AppState>>,
    delta: Res<Time>,
) {
    /// Each consecutive effect will take this many seconds less than the previous turn.
    const ACCELLERATION_SPEED_SECS: f32 = 0.0;
    /// default duration at the start of a effect queue.
    const STARTING_DURATION: f32 = 1.2;
    const MINIMUM_DURATION: f32 = 0.2;

    if timer.0.is_finished() {
        if let Some(effect) = effects_queue.0.pop_front() {
            #[cfg(feature = "detailed_logs")]
            println!("Displaying effect {effect:?}");

            if let ActionEffect::GameOver { .. } = effect {
                state.set(AppState::EndGame);
            }

            commands.insert_resource(EffectToDisplay(effect));

            let new_duration = (timer.0.duration().as_secs_f32() - ACCELLERATION_SPEED_SECS)
                .clamp(MINIMUM_DURATION, f32::MAX);
            timer.0.set_duration(Duration::from_secs_f32(new_duration));
            timer.0.reset();
        } else {
            commands.remove_resource::<EffectToDisplay>();
            timer
                .0
                .set_duration(Duration::from_secs_f32(STARTING_DURATION));
            return;
        }
    }

    timer.0.tick(delta.delta());
}

fn cancel_order(
    input: Res<ButtonInput<KeyCode>>,
    mut action_input_manager: ResMut<ActionInputManager>,
) {
    if input.just_pressed(KeyCode::KeyE) {
        action_input_manager
            .try_load_action(None)
            .expect("Should always be able to load an action of None.")
    }
}
