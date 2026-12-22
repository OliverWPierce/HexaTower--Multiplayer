#[cfg(debug_assertions)]
use bevy::log::info;
use bevy::{ecs::world::World, log::error};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    cards::{CardDirectory, CardId},
    forensic_action_descriptions::{
        ColorIndicators, ForensicDescribe, LinkedGamplayElement, TextSnippet,
    },
    markets::{MarketDirectory, MarketId, SlotInMarket},
    orders::OrderDirectory,
    pieces::{
        FacingHexDirection, IsWinCondition, OccupiedByPiece, OccupiesTile, Orders,
        OrdersReceivable, OwnsPieces, PieceOwnedByPlayer,
    },
    players::{
        self, ActivePlayer, Coins, HasNoWinCondtionYet, InventoryIndex, LifeState,
        PlayerCardInventory, PlayerDirectory, PlayerId, PlayerOrdersRemaining,
        apply_start_turn_effects, compute_player_state,
    },
    tile_based_actions::{
        InvalidSelection, SelectedTile, SelectedTooFewTiles, TileActionProcessCache,
    },
    tile_mapping::TileId,
    tiles::{MarketTile, TileDirectory, TileType},
};

#[derive(Debug, PartialEq, Clone)]
pub enum ActionEffect {
    ConvertedTileType {
        tile: TileId,
        new_type: TileType,
    },
    SpawnedNewMarket {
        tile: TileId,
        market: MarketId,
    },
    SpawnedPiece {
        tile: TileId,
        owner: PlayerId,
        archetype: crate::pieces::ArchetypeId,
        facing_direction: FacingHexDirection,
    },
    AddedCardToInventory {
        player: PlayerId,
        card: CardId,
        source: Option<TileId>,
    },
    AlteredCoins {
        player: PlayerId,
        delta_coins: i32,
        from_tile: Option<TileId>,
    },
    EndedTurn(PlayerId),
    BeganTurn(PlayerId),
    RemovedCardFromInventory {
        player: PlayerId,
        index: InventoryIndex,
    },
    IncreasedRemainingOrdersOfPiece {
        tile_of_piece: TileId,
    },
    ReducedRemainingOrdersOfPiece {
        tile_of_piece: TileId,
    },
    ReducedRemaingOrdersOfPlayer(PlayerId),
    IncreasedRemainingOrdersOfPlayer {
        receipient: PlayerId,
        source: Option<TileId>,
    },
    DamagedPiece {
        on_tile: TileId,
        hp_removed: u32,
    },
    HealedPiece {
        on_tile: TileId,
        hp_added: u32,
    },
    PieceKilled {
        on_tile: TileId,
    },
    GameOver {
        winner: Option<PlayerId>,
    },
    PieceRotated {
        on_tile: TileId,
        new_rotation: FacingHexDirection,
    },
    PieceMoved {
        from_tile: TileId,
        to_tile: TileId,
    },
    PlayerDied(PlayerId),
    PlayerKicked(PlayerId),
    PiecesSwapped(TileId, TileId),
    UpgradeMaxHealth(TileId, u32),
    UpgradeOrdersPerRound(TileId),
}

impl ForensicDescribe for ActionEffect {
    fn forensic_description(&self) -> Box<[crate::forensic_action_descriptions::TextSnippet]> {
        match self {
            ActionEffect::ConvertedTileType { tile, new_type } => [
                TextSnippet::new_basic_text(format!("Converted tile {:?}", tile.id())),
                TextSnippet::Link(LinkedGamplayElement::Tile(*new_type)),
                TextSnippet::new_basic_text("."),
            ]
            .into(),
            ActionEffect::SpawnedNewMarket { tile, market } => [
                TextSnippet::new_basic_text("Constructed "),
                TextSnippet::Link(LinkedGamplayElement::Market(*market)),
                TextSnippet::new_basic_text(format!("market on tile {:?}.", tile.id())),
            ]
            .into(),
            ActionEffect::SpawnedPiece {
                tile,
                owner,
                archetype,
                ..
            } => [
                TextSnippet::Link(LinkedGamplayElement::Player(*owner)),
                TextSnippet::new_basic_text(" deployed "),
                TextSnippet::Link(LinkedGamplayElement::Piece(*archetype)),
                TextSnippet::new_basic_text(format!("onto tile {:?}.", tile.id())),
            ]
            .into(),
            ActionEffect::AddedCardToInventory { player, card, .. } => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player)),
                TextSnippet::new_basic_text(" aquired "),
                TextSnippet::Link(LinkedGamplayElement::Card(*card)),
            ]
            .into(),
            ActionEffect::AlteredCoins {
                player,
                delta_coins,
                ..
            } => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player)),
                TextSnippet::new_basic_text(if delta_coins.signum() >= 0 {
                    "aquired"
                } else {
                    "yielded"
                }),
                TextSnippet::PlainText {
                    text: format!("{} coins", delta_coins.abs()),
                    color: Some(crate::forensic_action_descriptions::ColorIndicators::Money),
                },
            ]
            .into(),
            ActionEffect::EndedTurn(player_id) => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player_id)),
                TextSnippet::new_basic_text(" yeilded their turn."),
            ]
            .into(),
            ActionEffect::BeganTurn(player_id) => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player_id)),
                TextSnippet::new_basic_text(" inaugurated their turn"),
            ]
            .into(),
            ActionEffect::RemovedCardFromInventory { player, .. } => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player)),
                TextSnippet::new_basic_text(" discarded an item."),
            ]
            .into(),
            ActionEffect::IncreasedRemainingOrdersOfPiece { tile_of_piece } => {
                [TextSnippet::new_basic_text(format!(
                    "Piece on tile {:?} gained an order.",
                    tile_of_piece.id()
                ))]
                .into()
            }
            ActionEffect::ReducedRemainingOrdersOfPiece { tile_of_piece } => {
                [TextSnippet::new_basic_text(format!(
                    "Piece on tile {:?} dropped an order.",
                    tile_of_piece.id()
                ))]
                .into()
            }
            ActionEffect::ReducedRemaingOrdersOfPlayer(player_id) => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player_id)),
                TextSnippet::new_basic_text(" dropped an order."),
            ]
            .into(),
            ActionEffect::IncreasedRemainingOrdersOfPlayer { receipient, .. } => [
                TextSnippet::Link(LinkedGamplayElement::Player(*receipient)),
                TextSnippet::new_basic_text(" aquired an order"),
            ]
            .into(),
            ActionEffect::DamagedPiece {
                on_tile,
                hp_removed,
            } => [
                TextSnippet::new_basic_text(format!("Piece on tile {} took ", on_tile.id())),
                TextSnippet::PlainText {
                    text: format!("{} damage", *hp_removed),
                    color: Some(crate::forensic_action_descriptions::ColorIndicators::Damage),
                },
                TextSnippet::new_basic_text("."),
            ]
            .into(),
            ActionEffect::HealedPiece { on_tile, hp_added } => [
                TextSnippet::new_basic_text(format!("Piece on tile {} received ", on_tile.id())),
                TextSnippet::PlainText {
                    text: format!("{} hp.", *hp_added),
                    color: Some(crate::forensic_action_descriptions::ColorIndicators::Health),
                },
                TextSnippet::new_basic_text("."),
            ]
            .into(),
            ActionEffect::PieceKilled { on_tile } => [
                TextSnippet::new_basic_text(format!("Piece on tile {} ", on_tile.id())),
                TextSnippet::PlainText {
                    text: "died".into(),
                    color: Some(crate::forensic_action_descriptions::ColorIndicators::Damage),
                },
                TextSnippet::new_basic_text("."),
            ]
            .into(),
            ActionEffect::GameOver { winner } => {
                if let Some(winner) = winner {
                    [
                        TextSnippet::new_basic_text(" Game over:"),
                        TextSnippet::Link(LinkedGamplayElement::Player(*winner)),
                        TextSnippet::new_basic_text(" wins!"),
                    ]
                    .into()
                } else {
                    [TextSnippet::new_basic_text("Game over: DRAW")].into()
                }
            }
            ActionEffect::PieceRotated { on_tile, .. } => [TextSnippet::new_basic_text(format!(
                "Piece on tile {} rotated.",
                on_tile.id()
            ))]
            .into(),
            ActionEffect::PieceMoved { from_tile, to_tile } => {
                [TextSnippet::new_basic_text(format!(
                    "Piece moved from tile {} to tile {}.",
                    from_tile.id(),
                    to_tile.id(),
                ))]
                .into()
            }
            ActionEffect::PlayerDied(player_id) => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player_id)),
                TextSnippet::PlainText {
                    text: "died.".into(),
                    color: Some(ColorIndicators::Damage),
                },
            ]
            .into(),
            ActionEffect::PiecesSwapped(tile_id1, tile_id2) => {
                [TextSnippet::new_basic_text(format!(
                    "Pieces on tiles {} and {} swapped places.",
                    tile_id1.id(),
                    tile_id2.id(),
                ))]
                .into()
            }
            ActionEffect::UpgradeMaxHealth(tile_id, hp_increase) => [
                TextSnippet::new_basic_text(format!(
                    "Increased max health of piece on tile {} by",
                    tile_id.id()
                )),
                TextSnippet::PlainText {
                    text: format!(" {}.", hp_increase),
                    color: Some(ColorIndicators::Health),
                },
            ]
            .into(),
            ActionEffect::UpgradeOrdersPerRound(tile_id) => [TextSnippet::new_basic_text(format!(
                "Increased max orders of piece on tile {}.",
                tile_id.id()
            ))]
            .into(),
            ActionEffect::PlayerKicked(player_id) => [
                TextSnippet::Link(LinkedGamplayElement::Player(*player_id)),
                TextSnippet::PlainText {
                    text: " lost connection.".into(),
                    color: Some(ColorIndicators::Damage),
                },
            ]
            .into(),
        }
    }
}

#[derive(Default, Debug)]
pub struct ChangeLog(Vec<ActionEffect>);

impl ChangeLog {
    #[inline]
    pub fn read(&self) -> &[ActionEffect] {
        &self.0
    }
    #[inline]
    pub fn write(&mut self, effect: ActionEffect) {
        self.0.push(effect);
    }

    #[inline]
    pub fn append(&mut self, second_log: &mut ChangeLog) {
        self.0.append(&mut second_log.0);
    }
    #[inline]
    pub fn inner(self) -> Vec<ActionEffect> {
        self.0
    }
}

impl From<Vec<ActionEffect>> for ChangeLog {
    fn from(effects: Vec<ActionEffect>) -> Self {
        Self(effects)
    }
}
#[derive(Debug)]
pub enum RotationTileStates {
    ElligibleTiles(Box<[TileId]>),
    SelectedTile(TileId),
}

#[derive(Debug)]
pub enum ActionProcessCache {
    TileAction(TileActionProcessCache),
    Ex1,
}

impl ForensicDescribe for ActionProcessCache {
    fn forensic_description(&self) -> Box<[crate::forensic_action_descriptions::TextSnippet]> {
        match self {
            ActionProcessCache::TileAction(tile_action_process_cache) => {
                tile_action_process_cache.forensic_describe()
            }
            ActionProcessCache::Ex1 => todo!(),
        }
    }
}

impl From<TileActionProcessCache> for ActionProcessCache {
    fn from(cache: TileActionProcessCache) -> Self {
        ActionProcessCache::TileAction(cache)
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct BackendRequest {
    pub acting_player: PlayerId,
    pub request: RequestType,
}
#[derive(Debug, Deserialize, Serialize, Clone)]
pub enum RequestType {
    UseCard {
        inventory_index: InventoryIndex,
        input: InputData,
    },
    PurchaseCard {
        market_tile: TileId,
        slot_in_market: SlotInMarket,
    },
    EndTurn,
    UseOrder {
        tile: TileId,
        input: InputData,
        index_of_order: u8,
    },
}
#[derive(Debug, Deserialize, Serialize, Clone)]
pub enum InputData {
    SelectedTiles(Box<[SelectedTile]>),
    Ex1,
}
#[derive(Debug, Error)]
#[error(
    "The request contained a certain type of additional input data, but it did not match the input expected by the action."
)]
struct UnexpectedInputType;

#[derive(Debug, Error)]
#[error("It is not player {0:?}'s turn.")]
struct NotPlayersTurn(PlayerId);

#[derive(Debug, Error)]
#[error("Player {0:?} is dead and cannot make requests")]
struct PlayerIsDead(PlayerId);

#[derive(Debug, Error)]
pub enum PurchaseCardError {
    #[error("Tile {0:?} is not a market tile.")]
    TileIsNotMarket(TileId),
    #[error("The player does not have a piece occupying tile {0:?}.")]
    PlayerDoesNotOccupyTile(TileId),
    #[error("The player cannot afford this card.")]
    NotEnoughCoins,
    #[error("No card availible at this index at the market tile.")]
    IndexOutOfBounds,
}

#[derive(Debug, Error)]
#[error("Tile {0:?} is vacant.")]
struct NoPieceOnTile(TileId);

#[derive(Debug, Error)]
pub enum ExecuteOrderError {
    #[error("The peice has no orders remaining for this round.")]
    PieceHasNoRemainingOrders,
    #[error("The acting player is out of orders for this roudn.")]
    PlayerHasNoRemainingOrders,
    #[error("The piece does not belong to the acting player.")]
    PieceNotOwnedByPlayer,
    #[error(
        "Tried and failed to find an order on the piece at index {0:?}. This could be because it was an option of None, or because the index was greater than the array of orders could hold."
    )]
    PieceHasNoOrderAtIndex(u8),
}

pub fn try_consume_request(
    request_to_process: BackendRequest,
    world: &mut World,
) -> anyhow::Result<ChangeLog> {
    if request_to_process.acting_player != world.resource::<ActivePlayer>().0 {
        return Err(NotPlayersTurn(request_to_process.acting_player).into());
    }

    if compute_player_state(
        world,
        *world
            .resource::<PlayerDirectory>()
            .get(request_to_process.acting_player),
    ) == LifeState::Dead
    {
        error!("The active player is dead and still attempting to make requests! Bad bad bad...");
        return Err(PlayerIsDead(request_to_process.acting_player).into());
    }

    let player_states_before_action = world
        .resource::<PlayerDirectory>()
        .list()
        .iter()
        .map(|&player| compute_player_state(world, player))
        .collect::<Box<_>>();

    let mut log = match request_to_process.request {
        RequestType::UseCard {
            inventory_index,
            input,
        } => {
            let player_ent = *world
                .resource::<PlayerDirectory>()
                .get(request_to_process.acting_player);

            let card = world
                .get::<PlayerCardInventory>(player_ent)
                .unwrap()
                .get_card(inventory_index)?;

            let action_cache = world
                .resource::<CardDirectory>()
                .get_card(card)?
                .functionality
                .action_cache(world, world.resource::<ActivePlayer>().0)?;

            let mut log = match action_cache {
                ActionProcessCache::TileAction(mut tile_action_process_cache) => {
                    let InputData::SelectedTiles(selections) = input else {
                        return Result::Err(UnexpectedInputType.into());
                    };

                    let mut i = 0;

                    while let Some(cache_selected) =
                        tile_action_process_cache.selected_tiles().get(i)
                    {
                        if let Some(user_selected) = selections.get(i) {
                            if user_selected == cache_selected {
                                i += 1;
                                continue;
                            }
                            return Err(InvalidSelection(user_selected.id).into());
                        } else {
                            return Err(SelectedTooFewTiles.into());
                        }
                    }

                    while let Some(user_selected) = selections.get(i) {
                        i += 1;
                        tile_action_process_cache
                            .try_select_tile_and_update_elligibility(*user_selected, world)?
                    }

                    tile_action_process_cache.try_execute(world)?
                }
                ActionProcessCache::Ex1 => todo!(),
            };

            world
                .get_mut::<PlayerCardInventory>(player_ent)
                .unwrap()
                .remove_card(inventory_index);

            log.write(ActionEffect::RemovedCardFromInventory {
                player: request_to_process.acting_player,
                index: inventory_index,
            });

            log
        }
        RequestType::PurchaseCard {
            market_tile,
            slot_in_market,
        } => {
            let tile_entity = world.resource::<TileDirectory>().get_entity(market_tile);
            let player_ent = *world
                .resource::<PlayerDirectory>()
                .get(request_to_process.acting_player);

            if let Some(occupying_piece) = world.get::<OccupiedByPiece>(tile_entity)
                && let Some(owner) = world.get::<PieceOwnedByPlayer>(occupying_piece.piece())
                && player_ent == owner.0
            {
                let market = world
                    .get::<MarketTile>(tile_entity)
                    .ok_or(PurchaseCardError::TileIsNotMarket(market_tile))?
                    .0;

                let (card, price) = *world
                    .resource::<MarketDirectory>()
                    .get_market(market)?
                    .get_card_and_price(slot_in_market);

                if world.get::<Coins>(player_ent).unwrap().0 >= price.0 {
                    world
                        .get_mut::<PlayerCardInventory>(player_ent)
                        .unwrap()
                        .try_add_card(card)?;
                    world.get_mut::<Coins>(player_ent).unwrap().0 -= price.0;

                    let mut log = ChangeLog::default();

                    log.write(ActionEffect::AlteredCoins {
                        player: request_to_process.acting_player,
                        delta_coins: -(price.0 as i32),
                        from_tile: Some(market_tile),
                    });

                    log.write(ActionEffect::AddedCardToInventory {
                        player: request_to_process.acting_player,
                        card,
                        source: Some(market_tile),
                    });

                    log
                } else {
                    Err(PurchaseCardError::NotEnoughCoins)?
                }
            } else {
                Err(PurchaseCardError::PlayerDoesNotOccupyTile(market_tile))?
            }
        }
        RequestType::EndTurn => {
            let exiting_player = world.resource::<ActivePlayer>().0;

            let mut log = ChangeLog::default();

            log.write(ActionEffect::EndedTurn(exiting_player));

            log.append(&mut players::apply_end_turn_effects(world, exiting_player));

            start_next_turn(world, &mut log);

            log
        }
        RequestType::UseOrder {
            tile,
            input,
            index_of_order,
        } => {
            let piece = world
                .get::<OccupiedByPiece>(world.resource::<TileDirectory>().get_entity(tile))
                .ok_or(NoPieceOnTile(tile))?
                .piece();

            if world.get::<OrdersReceivable>(piece).unwrap().currently < 1 {
                return Err(ExecuteOrderError::PieceHasNoRemainingOrders.into());
            }

            let acting_player = *world
                .resource::<PlayerDirectory>()
                .get(request_to_process.acting_player);

            if world
                .get::<PlayerOrdersRemaining>(acting_player)
                .unwrap()
                .remaining
                < 1
            {
                return Err(ExecuteOrderError::PlayerHasNoRemainingOrders.into());
            }

            if world.get::<PieceOwnedByPlayer>(piece).unwrap().0 != acting_player {
                return Err(ExecuteOrderError::PieceNotOwnedByPlayer.into());
            }

            let desired_order = world.resource::<OrderDirectory>().get_order(
                world
                    .get::<Orders>(piece)
                    .unwrap()
                    .0
                    .get(index_of_order as usize)
                    .ok_or(ExecuteOrderError::PieceHasNoOrderAtIndex(index_of_order))?
                    .ok_or(ExecuteOrderError::PieceHasNoOrderAtIndex(index_of_order))?,
            )?;

            let action = desired_order.functionality.action_cache(tile, world)?;

            let mut change_log = ChangeLog::default();

            // We haven't actually made these changes yet, but we want them to appear to the player before the action actually fires. If the action somehow fails, the changelog isn't emitted, so this doesn't introduce a visual bug.
            change_log.write(ActionEffect::ReducedRemaingOrdersOfPlayer(
                request_to_process.acting_player,
            ));
            change_log.write(ActionEffect::ReducedRemainingOrdersOfPiece {
                tile_of_piece: tile,
            });

            match action {
                ActionProcessCache::TileAction(mut tile_action_process_cache) => {
                    let InputData::SelectedTiles(tiles_to_use_order_on) = input else {
                        return Err(UnexpectedInputType.into());
                    };

                    let mut i = 0;

                    while let Some(cache_selected) =
                        tile_action_process_cache.selected_tiles().get(i)
                    {
                        if let Some(user_selected) = tiles_to_use_order_on.get(i) {
                            if user_selected == cache_selected {
                                i += 1;
                                continue;
                            }
                            return Err(InvalidSelection(user_selected.id).into());
                        } else {
                            return Err(SelectedTooFewTiles.into());
                        }
                    }

                    while let Some(user_selected) = tiles_to_use_order_on.get(i) {
                        i += 1;
                        tile_action_process_cache
                            .try_select_tile_and_update_elligibility(*user_selected, world)?
                    }

                    change_log.append(&mut tile_action_process_cache.try_execute(world)?);
                }
                ActionProcessCache::Ex1 => todo!(),
            }

            if let Some(mut orders) = world.get_mut::<OrdersReceivable>(piece) {
                orders.currently -= 1
            }

            world
                .get_mut::<PlayerOrdersRemaining>(acting_player)
                .unwrap()
                .remaining -= 1;

            change_log
        }
    };

    let mut player_killed_self = false;

    let player_states_after_action = world
        .resource::<PlayerDirectory>()
        .list()
        .iter()
        .map(|&player| compute_player_state(world, player))
        .collect::<Box<[_]>>();

    for (index, (prior_state, new_state)) in player_states_before_action
        .iter()
        .copied()
        .zip(player_states_after_action)
        .enumerate()
    {
        if !(prior_state == LifeState::Alive && new_state == LifeState::Dead) {
            continue;
        }

        log.write(ActionEffect::PlayerDied(
            world.resource::<PlayerDirectory>().make_id(index as u8)?,
        ));

        if world.resource::<ActivePlayer>().0.id() == index as u8 {
            player_killed_self = true;
        }
    }

    let surviving_players = world
        .resource::<PlayerDirectory>()
        .list()
        .iter()
        .filter(|&&player| compute_player_state(world, player) == LifeState::Alive)
        .collect::<Box<[_]>>();

    match surviving_players.len() {
        0 => log.write(ActionEffect::GameOver { winner: None }),
        1 => log.write(ActionEffect::GameOver {
            winner: Some(
                *world
                    .get::<PlayerId>(**surviving_players.first().unwrap())
                    .unwrap(),
            ),
        }),
        _ => {
            if player_killed_self {
                log.write(ActionEffect::EndedTurn(world.resource::<ActivePlayer>().0));
                start_next_turn(world, &mut log);
                if request_to_process.acting_player == world.resource::<ActivePlayer>().0 {
                    // the start turn function couldn't find a player who survived their start-turn cycle, so the game ends.
                    log.write(ActionEffect::GameOver { winner: None });
                }
            }
        }
    }

    #[cfg(feature = "detailed_logs")]
    println!("Change log is as follows {:?}", log);

    Ok(log)
}

/// Note, if no players are viable to take over the turn, the turn will logically remain the current player's; this indicates that the game should end.
#[inline]
fn start_next_turn(world: &mut World, log: &mut ChangeLog) {
    let exiting_player = world.resource::<ActivePlayer>().0;

    let (preceding_players, next_players) = world
        .resource::<PlayerDirectory>()
        .list()
        .split_at(exiting_player.id() as usize);

    for player in next_players
        .iter()
        .skip(1)
        .chain(preceding_players)
        .copied()
        .collect::<Box<[_]>>()
    {
        if compute_player_state(world, player) == LifeState::Dead {
            continue;
        }

        let id = *world.get::<PlayerId>(player).unwrap();

        // we've found a candidate for the next player!
        log.write(ActionEffect::BeganTurn(id));
        log.append(&mut apply_start_turn_effects(world, id));

        // now we see if they died at the start of their turn...
        if compute_player_state(world, player) != LifeState::Dead {
            world.resource_mut::<ActivePlayer>().0 = id;
            return;
        } else {
            log.write(ActionEffect::PlayerDied(id));
            log.write(ActionEffect::EndedTurn(id));
        }
    }

    #[cfg(debug_assertions)]
    info!(
        "No viable candidate found to replace the active player. The game should be ending during the changelog of this request."
    )
}

pub fn kick_player(kick_player: PlayerId, world: &mut World) -> ChangeLog {
    let mut change_log = ChangeLog::default();

    change_log.write(ActionEffect::PlayerKicked(kick_player));

    let player_ent = *world.resource::<PlayerDirectory>().get(kick_player);

    world.entity_mut(player_ent).remove::<HasNoWinCondtionYet>();

    world
        .get::<OwnsPieces>(player_ent)
        .map(|pieces| pieces.list())
        .unwrap_or_default()
        .iter()
        .filter(|&&piece| world.get::<IsWinCondition>(piece).is_some())
        .copied()
        .collect::<Box<[_]>>()
        .iter()
        .for_each(|piece| {
            change_log.write(ActionEffect::PieceKilled {
                on_tile: *world
                    .get::<TileId>(world.get::<OccupiesTile>(*piece).unwrap().0)
                    .unwrap(),
            });

            world.despawn(*piece);
        });

    debug_assert!(compute_player_state(world, player_ent) == LifeState::Dead);
    change_log.write(ActionEffect::PlayerDied(kick_player));

    if world.resource::<ActivePlayer>().0 == kick_player {
        change_log.write(ActionEffect::EndedTurn(world.resource::<ActivePlayer>().0));
        start_next_turn(world, &mut change_log);

        let surviving_players = world
            .resource::<PlayerDirectory>()
            .list()
            .iter()
            .filter(|&&player| compute_player_state(world, player) == LifeState::Alive)
            .collect::<Box<[_]>>();

        match surviving_players.len() {
            0 => change_log.write(ActionEffect::GameOver { winner: None }),
            1 => change_log.write(ActionEffect::GameOver {
                winner: Some(
                    *world
                        .get::<PlayerId>(**surviving_players.first().unwrap())
                        .unwrap(),
                ),
            }),
            _ => (),
        }
    }

    change_log
}

// fn maybe_validate_selections(
//     cache: &mut TileActionProcessCache,
//     user_selections: &[SelectedTile],
// ) -> Result<(), anyhow::Error> {
//     let mut i = 0;
//     let selected_tiles = cache.selected_tiles();

//     loop {
//         if let Some(cache_selected) = cache.selected_tiles().get(i) {
//             if let Some(user_selected) = user_selections.get(i) {
//                 if user_selected == cache_selected {
//                     i += 1;
//                     continue;
//                 }
//                 return Err(InvalidSelection(user_selected.id).into());
//             } else {
//                 return Err(SelectedTooFewTiles.into());
//             }
//         } else {
//             break;
//         }
//     }

//     while let Some(user_selected) = user_selections.get(i) {
//         i += 1;
//         cache.try_select_tile_and_update_elligibility(*user_selected, world)?
//     }

//     Ok(())
// }
