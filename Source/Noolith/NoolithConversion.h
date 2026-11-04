#pragma once

#include "CoreMinimal.h"

/** True while noolith.Convert is running (it converts on a background thread). */
NOOLITH_API bool NoolithIsConverting();

/** Names of the installed games noolith.Convert accepts ("soc_original", "cop_ee", ...). */
NOOLITH_API TArray<FString> NoolithDetectGameNames();
