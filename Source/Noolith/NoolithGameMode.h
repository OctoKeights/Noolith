#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "NoolithGameMode.generated.h"

/**
 * Game mode for playing a level: the first-person player (ANoolithCharacter) and the HUD with the
 * level picker. The main menu map uses ANoolithMenuGameMode instead.
 * Later this will own the game profile (SoC / CS / CoP) and start the
 * X-Ray simulation layer (A-Life, scripts) once converted game data is found.
 */
UCLASS()
class NOOLITH_API ANoolithGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ANoolithGameMode();

	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
	virtual void StartPlay() override;
};
