use bevy::ecs::{component::Component, entity::Entity, resource::Resource, world::World};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    markets::MarketId,
    orders::OrderId,
    players::{Coins, PlayerDirectory, PlayerId, PlayerOrdersRemaining},
    requests::{ActionEffect, ChangeLog},
    tile_mapping::{
        HexVector2d, NORTH, NORTH_EAST, NORTH_WEST, SOUTH, SOUTH_EAST, SOUTH_WEST, TileId,
    },
    tiles::TileDirectory,
};

#[derive(Debug, Resource)]
pub struct ArchetypeDirectory(Box<[LogicalPieceArchetype]>);

pub fn initialize_pieces(world: &mut World, piece_archetypes: Box<[LogicalPieceArchetype]>) {
    let _ = world.register_component::<OccupiedByPiece>();
    let _ = world.register_component::<IsSpawnPoint>();
    let _ = world.register_component::<PieceOwnedByPlayer>();
    let _ = world.register_component::<OwnsPieces>();
    let _ = world.register_component::<IsWinCondition>();
    let _ = world.register_component::<GivesExtraPlayerOrder>();
    let _ = world.register_component::<Health>();
    let _ = world.register_component::<OrdersReceivable>();
    let _ = world.register_component::<PlayerOrdersRemaining>();
    let _ = world.register_component::<MonetaryValue>();
    let _ = world.register_component::<FacingHexDirection>();
    let _ = world.register_component::<OccupiesTile>();

    world.insert_resource(ArchetypeDirectory(piece_archetypes));
}

#[derive(Debug, Clone)]
pub struct LogicalPieceArchetype {
    pub max_health: u32,
    pub orders_per_round: u8,
    pub orders: Orders,
    pub gives_extra_player_order: bool,
    pub default_monetary_value: u32,
    pub is_win_condition: bool,
    pub is_spawnpoint: bool,
    pub creates_market: Option<MarketId>,
}

#[derive(Debug, Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ArchetypeId(pub u32);

#[derive(Debug, Error)]
#[error{"Tried to get a piece archetype which did not exist for this game {0:?}."}]
pub struct InvaildIDErr(pub ArchetypeId);

#[derive(Debug, Component)]
pub struct IsSpawnPoint;

impl ArchetypeDirectory {
    pub fn get_archetype(
        &self,
        archetype: ArchetypeId,
    ) -> Result<&LogicalPieceArchetype, InvaildIDErr> {
        self.0
            .get(archetype.0 as usize)
            .ok_or(InvaildIDErr(archetype))
    }
}

#[derive(Clone, Component, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[relationship(relationship_target = OccupiedByPiece)]
pub struct OccupiesTile(pub Entity);
#[derive(Clone, Component, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[relationship_target(relationship = OccupiesTile)]
pub struct OccupiedByPiece(Entity);

impl OccupiedByPiece {
    #[inline]
    pub fn piece(&self) -> Entity {
        self.0
    }
}

#[derive(Component, Default)]
#[relationship_target(relationship = PieceOwnedByPlayer, linked_spawn)]
pub struct OwnsPieces(Vec<Entity>);

impl OwnsPieces {
    pub fn list(&self) -> &[Entity] {
        &self.0
    }
}

/// It is important to note that not all piece's have owners. For example, if a player dies and their pieces are for sale, their pieces lack an owner.
#[derive(Component)]
#[relationship(relationship_target = OwnsPieces)]
pub struct PieceOwnedByPlayer(pub Entity);

#[derive(Component)]
pub struct Health {
    pub max: u32,
    pub current: u32,
    pub tier: u8,
}

#[inline]
pub fn heal(piece: Entity, amount: u32, world: &mut World, piece_on_tile: TileId) -> ChangeLog {
    let mut hp = world
        .get_mut::<Health>(piece)
        .expect("all pieces have info about their health.");
    hp.current = std::cmp::min(hp.current + amount, hp.max);

    let mut log = ChangeLog::default();
    log.write(ActionEffect::HealedPiece {
        on_tile: piece_on_tile,
        hp_added: amount,
    });

    log
}

#[derive(Debug, Component, Clone)]
pub struct Orders(pub [Option<OrderId>; 5]);

#[derive(Debug, Component)]
pub struct OrdersReceivable {
    pub per_round: u8,
    pub currently: u8,
    pub tier: u8,
}
#[derive(Debug, Component)]
#[component(storage = "SparseSet")]
pub struct GivesExtraPlayerOrder;

#[derive(Debug, Component)]
pub struct MonetaryValue(pub u32);

/// panics if there is no piece on the Tile.
pub fn damage_and_maybe_kill_piece(
    damage: u32,
    on_tile: TileId,
    attacking_player: Option<PlayerId>,
    change_log: &mut ChangeLog,
    world: &mut World,
) {
    let piece = world
        .get::<OccupiedByPiece>(world.resource::<TileDirectory>().get_entity(on_tile))
        .unwrap()
        .piece();

    let current_health = &mut world
        .get_mut::<Health>(piece)
        .expect("All pieces have a component giving information about their health.")
        .current;

    *current_health = current_health.saturating_sub(damage);

    change_log.write(ActionEffect::DamagedPiece {
        on_tile,
        hp_removed: damage,
    });

    //handle piece death
    if *current_health == 0 {
        change_log.write(ActionEffect::PieceKilled { on_tile });

        if let Some(player) = attacking_player {
            let coins_to_give_killer = world.get::<MonetaryValue>(piece).unwrap().0;
            world
                .get_mut::<Coins>(*world.resource::<PlayerDirectory>().get(player))
                .unwrap()
                .0 += coins_to_give_killer;
            change_log.write(ActionEffect::AlteredCoins {
                player: attacking_player.unwrap(),
                delta_coins: coins_to_give_killer as i32,
                from_tile: Some(on_tile),
            });
        }

        world.despawn(piece);
    }
}

#[derive(Debug, Component)]
pub struct IsWinCondition;

#[derive(
    Debug, Default, Component, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum FacingHexDirection {
    #[default]
    North,
    NorthEast,
    NorthWest,
    SouthWest,
    South,
    SouthEast,
}

impl FacingHexDirection {
    #[inline]
    pub fn left(self) -> Self {
        match self {
            FacingHexDirection::North => FacingHexDirection::NorthWest,
            FacingHexDirection::NorthEast => FacingHexDirection::North,
            FacingHexDirection::NorthWest => FacingHexDirection::SouthWest,
            FacingHexDirection::SouthWest => FacingHexDirection::South,
            FacingHexDirection::South => FacingHexDirection::SouthEast,
            FacingHexDirection::SouthEast => Self::NorthEast,
        }
    }

    #[inline]
    pub fn right(self) -> Self {
        match self {
            FacingHexDirection::North => FacingHexDirection::NorthEast,
            FacingHexDirection::NorthEast => FacingHexDirection::SouthEast,
            FacingHexDirection::NorthWest => FacingHexDirection::North,
            FacingHexDirection::SouthWest => FacingHexDirection::NorthWest,
            FacingHexDirection::South => FacingHexDirection::SouthWest,
            FacingHexDirection::SouthEast => Self::South,
        }
    }
}

impl From<FacingHexDirection> for HexVector2d {
    #[inline]
    fn from(direction: FacingHexDirection) -> Self {
        match direction {
            FacingHexDirection::NorthEast => NORTH_EAST,
            FacingHexDirection::North => NORTH,
            FacingHexDirection::NorthWest => NORTH_WEST,
            FacingHexDirection::SouthWest => SOUTH_WEST,
            FacingHexDirection::South => SOUTH,
            FacingHexDirection::SouthEast => SOUTH_EAST,
        }
    }
}
