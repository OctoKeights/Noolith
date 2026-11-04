#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "GameFramework/HUD.h"
#include "NoolithMenuGameMode.generated.h"

class SWidget;

/** Game mode of the main menu map (L_NoolithMenu): no player, just the menu (ANoolithMenuHUD). */
UCLASS()
class NOOLITH_API ANoolithMenuGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	ANoolithMenuGameMode();
	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
};

/**
 * The main menu: Play (every converted level of every game), Install (detect and convert the
 * installed games), Settings (graphics quality, view, sound and Noolith's options, saved) and Quit.
 */
UCLASS()
class NOOLITH_API ANoolithMenuHUD : public AHUD
{
	GENERATED_BODY()

public:
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

private:
	TSharedPtr<SWidget> Menu;
};
