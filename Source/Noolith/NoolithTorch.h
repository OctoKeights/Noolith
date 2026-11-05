#pragma once

#include "CoreMinimal.h"

/**
 * The player's torch as the game defines it (CTorch::net_Spawn): [device_torch] in the item configs
 * names the torch's model, and the model's user data (or the file it #includes, e.g.
 * models\objects\light_night.ltx in Call of Pripyat) holds [torch_definition]. The *_r2 values are
 * the ones the game's DX9+ renderers use. Defaults: Call of Pripyat's.
 */
struct FNoolithTorchDef
{
	FLinearColor Color = FLinearColor(0.6f, 0.55f, 0.55f); // color_r2
	float Range = 1500.0f;                                 // range_r2 (cm)
	FLinearColor OmniColor = FLinearColor(1.0f, 1.0f, 1.0f); // omni_color_r2: a small light around the player
	float OmniRange = 75.0f;                               // omni_range_r2 (cm)
	float SpotAngle = 75.0f;                               // spot_angle: the whole cone, degrees
	FString SpotTexture = TEXT("internal\\internal_light_torch_r2");
	FString SoundOn, SoundOff;                             // [device_torch] snd_turn_on / snd_turn_off, if any
};

/** Reads the torch from a converted game (DataDir: ConvertedData/<game>). False: defaults kept. */
bool NoolithLoadTorchDef(const FString& DataDir, FNoolithTorchDef& Out);
