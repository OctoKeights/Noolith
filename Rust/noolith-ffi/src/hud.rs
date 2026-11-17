//! The HUD's plain helpers through the C interface, which need no player's
//! game: what Unreal's NoolithPlayerHud.cpp asks besides the hands
//! (`noolith_game_hands`).

use crate::{NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::game::player_hud::PlayerHud;
use std::ffi::c_void;

/// Gives each name a hands motion may have in a model to `each`, as X-Ray looks
/// them up (`player_hud_motion_container::load`): the name itself, then its
/// numbered variants name0 to name7. X-Ray plays one of the variants the model
/// has at random, or else the name.
///
/// # Safety
/// `motion` as [`NoolithStr::bytes`]; `each` is null or callable with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_hud_each_motion_variant(
    motion: NoolithStr,
    each: NoolithEachStr,
    user: *mut c_void,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            for name in PlayerHud::motion_variants(&motion.game()) {
                each_text(each, user, &name);
            }
            Ok(())
        })
    }
}
