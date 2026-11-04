#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Info.h"
#include "NoolithTestBootstrap.generated.h"

/**
 * Sets up a test scene when Play is pressed, so the console commands don't have to be typed.
 *
 * On BeginPlay it selects the game (noolith.Game), converts it first if no converted data is
 * found (noolith.Convert, then waits for it to finish), loads the level (noolith.LoadLevel),
 * spawns the models (noolith.SpawnModel) and finally runs any extra console commands.
 *
 * Placed in the test map made by the editor command noolith.CreateTestLevel. Change what it
 * loads in its Details panel.
 */
UCLASS(meta = (DisplayName = "Noolith Test Bootstrap"))
class NOOLITH_API ANoolithTestBootstrap : public AInfo
{
	GENERATED_BODY()

public:
	ANoolithTestBootstrap();

	/** Converted game to use: soc_original, cs_original, cop_original, soc_ee, cs_ee or cop_ee. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	FString Game = TEXT("cop_original");

	/** Level to load, e.g. zaton, jupiter, pripyat. Empty = no level. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	FString Level = TEXT("zaton");

	/** Models to place in front of the player after the level loads. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	TArray<FString> Models;

	/** If the game hasn't been converted yet, convert it first (can take a while), then load. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	bool bConvertIfMissing = true;

	/** Console commands run last, e.g. "noolith.LevelLights 0" or "stat fps". */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	TArray<FString> ExtraCommands;

protected:
	virtual void BeginPlay() override;

private:
	void Start();
	void WaitForConversion();
	void BuildScene();
	void WaitForLevel();
	void FinishScene();
	void Run(const FString& Command);
	FString ManifestPath() const;

	FTimerHandle Timer;
};
