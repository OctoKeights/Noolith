#pragma once

// The Noolith module's log. Not Noolith.h: Windows doesn't tell that name from noolith.h,
// the game core's C interface, which a quoted include in this folder would then find instead.

#include "CoreMinimal.h"

DECLARE_LOG_CATEGORY_EXTERN(LogNoolith, Log, All);
