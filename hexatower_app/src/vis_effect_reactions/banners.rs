use bevy::color::palettes::tailwind::*;
pub use bevy::prelude::*;
use core_game_logic::{players::PlayerData, requests::ActionEffect};

use crate::{
    functional_assets::PlayerNames, inputs_interface::EffectToDisplay,
    vis_effect_reactions::UserBannerMessage,
};

pub fn banners(
    effect: Res<EffectToDisplay>,
    mut writer: MessageWriter<UserBannerMessage>,
    names: Res<PlayerNames>,
    player_colors: Res<PlayerData<Color>>,
) {
    let banner_info: (Color, String) = match effect.0 {
        ActionEffect::BeganTurn(player) => (
            *player_colors.get(player),
            format!("Beginning {}'s turn!", names.get(player)),
        ),
        ActionEffect::EndedTurn(player) => (
            *player_colors.get(player),
            format!("{} ended their turn!", names.get(player)),
        ),
        ActionEffect::PlayerDied(player) => (
            *player_colors.get(player),
            format!("{} died!", names.get(player)),
        ),
        ActionEffect::GameOver {
            winner: Some(player),
        } => (
            *player_colors.get(player),
            format!("{} won!", names.get(player)),
        ),
        ActionEffect::GameOver { winner: None } => (Color::Srgba(ZINC_800), "Draw!".into()),
        ActionEffect::PlayerKicked(player) => (
            *player_colors.get(player),
            format!("{} lost connection!", names.get(player)),
        ),
        _ => return,
    };

    writer.write(UserBannerMessage {
        text: banner_info.1,
        background_color: banner_info.0,
    });
}
