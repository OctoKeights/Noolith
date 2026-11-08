#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Info.h"
#include "NoolithTestBootstrap.generated.h"

/**
 * Loads the level chosen in the main menu (or by noolith.Test) when the level map starts.
 *
 * On BeginPlay it selects the game (noolith.Game), loads the level (noolith.LoadLevel, which
 * converts the game first if needed), spawns the models (noolith.SpawnModel) and finally runs
 * any extra console commands. With no level chosen it opens the main menu instead, so playing
 * the level map directly doesn't load anything by itself.
 *
 * Placed in the level map made by the editor command noolith.CreateTestLevel. Setting Level in
 * its Details panel makes Play load that level directly.
 */
UCLASS(meta = (DisplayName = "Noolith Test Bootstrap"))
class NOOLITH_API ANoolithTestBootstrap : public AInfo
{
	GENERATED_BODY()

public:
	ANoolithTestBootstrap();

	/** Converted game to use: soc_original, cs_original, cop_original, soc_ee, cs_ee, cop_ee or anomaly. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	FString Game = TEXT("cop_original");

	/** Level to load, e.g. zaton, jupiter, pripyat. Empty = open the main menu to choose one. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	FString Level;

	/** Models to place in front of the player after the level loads. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	TArray<FString> Models;

	/** Console commands run last, e.g. "noolith.LevelLights 0" or "stat fps". */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Noolith")
	TArray<FString> ExtraCommands;

	/** Commands for the next Play only, set by noolith.Test and not saved with the map; run after ExtraCommands. */
	static TArray<FString> OnceCommands;

protected:
	virtual void BeginPlay() override;

private:
	void Start();
	void BuildScene();
	void WaitForLevel();
	void FinishScene();
	void Run(const FString& Command);

	FTimerHandle Timer;
};
