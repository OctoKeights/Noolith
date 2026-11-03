#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "NoolithGameMode.generated.h"

/**
 * Root game mode for Noolith.
 * Later this will own the game profile (SoC / CS / CoP) and start the
 * X-Ray simulation layer (A-Life, scripts) once converted game data is found.
 */
UCLASS()
class NOOLITH_API ANoolithGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ANoolithGameMode();

	virtual void StartPlay() override;
};
