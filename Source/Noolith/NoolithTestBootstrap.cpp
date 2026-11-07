#include "NoolithTestBootstrap.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithLevelActor.h"
#include "NoolithLevelMenu.h"

#include "Engine/Engine.h"
#include "GameFramework/GameModeBase.h"
#include "Kismet/GameplayStatics.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/FileManager.h"
#include "Misc/Paths.h"
#include "TimerManager.h"

ANoolithTestBootstrap::ANoolithTestBootstrap()
{
	Models.Add(TEXT("dynamics/weapons/wpn_lr300/wpn_lr300"));
}

void ANoolithTestBootstrap::BeginPlay()
{
	Super::BeginPlay();
	// Wait one tick so the player controller and pawn exist (LoadLevel and SpawnModel use them).
	GetWorldTimerManager().SetTimerForNextTick(this, &ANoolithTestBootstrap::Start);
}

void ANoolithTestBootstrap::Run(const FString& Command)
{
	UE_LOG(LogNoolith, Display, TEXT("Noolith test bootstrap: %s"), *Command);
	if (GEngine)
	{
		GEngine->Exec(GetWorld(), *Command);
	}
}

void ANoolithTestBootstrap::Start()
{
	// Opened from the main menu: "?NoolithGame=cop_original?NoolithLevel=zaton" overrides the defaults.
	if (const AGameModeBase* GameMode = GetWorld()->GetAuthGameMode())
	{
		const FString OptionGame = UGameplayStatics::ParseOption(GameMode->OptionsString, TEXT("NoolithGame"));
		const FString OptionLevel = UGameplayStatics::ParseOption(GameMode->OptionsString, TEXT("NoolithLevel"));
		if (!OptionGame.IsEmpty())
		{
			Game = OptionGame;
		}
		if (!OptionLevel.IsEmpty())
		{
			Level = OptionLevel;
			Models.Reset(); // a chosen level, not a test scene
		}
	}

	// Played without a level chosen (not from the main menu, not by noolith.Test): nothing loads,
	// the main menu picks one.
	if (Level.IsEmpty())
	{
		FNoolithLevelMenu::OpenMainMenu(this);
		return;
	}

	if (!Game.IsEmpty())
	{
		Run(TEXT("noolith.Game ") + Game);
	}
	// noolith.LoadLevel converts the game first if its data is missing or out of date.
	BuildScene();
}

void ANoolithTestBootstrap::BuildScene()
{
	if (!Level.IsEmpty())
	{
		Run(TEXT("noolith.LoadLevel ") + Level);
		// The level builds over several frames; place the models once the player has been moved in.
		GetWorldTimerManager().SetTimer(Timer, this, &ANoolithTestBootstrap::WaitForLevel, 0.25f, true);
		return;
	}
	FinishScene();
}

void ANoolithTestBootstrap::WaitForLevel()
{
	for (TActorIterator<ANoolithLevelActor> It(GetWorld()); It; ++It)
	{
		if (It->IsBuilding())
		{
			return;
		}
	}
	GetWorldTimerManager().ClearTimer(Timer);
	FinishScene();
}

void ANoolithTestBootstrap::FinishScene()
{
	for (const FString& Model : Models)
	{
		if (!Model.IsEmpty())
		{
			Run(TEXT("noolith.SpawnModel ") + Model);
		}
	}
	for (const FString& Command : ExtraCommands)
	{
		if (!Command.IsEmpty())
		{
			Run(Command);
		}
	}
}
