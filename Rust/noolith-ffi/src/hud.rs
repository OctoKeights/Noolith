//! The HUD's plain helpers through the C interface, which need no player's game: what
//! Unreal's NoolithPlayerHud.cpp asks besides the hands (`noolith_game_hands`).

use crate::{each_text, guard, NoolithEachStr, NoolithStr};
use noolith_data::game::player_hud::PlayerHud;
use std::ffi::c_void;

/// The names a hands motion may have in a model, as X-Ray looks them up
/// (player_hud_motion_container::load): the name itself, then its numbered variants name0 ..
/// name7, of which X-Ray plays one the model has at random, else the name.
///
/// # Safety
/// `motion` as [`NoolithStr::bytes`]; `each` null or callable with `user`.
#[no_mangle]
pub unsafe extern "C" fn noolith_hud_each_motion_variant(
    motion: NoolithStr,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    guard((), || {
        for name in PlayerHud::motion_variants(&motion.game()) {
            each_text(each, user, &name);
        }
        Ok(())
    })
}
