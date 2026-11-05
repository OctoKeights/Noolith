#include "NoolithTestBootstrap.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithLevelActor.h"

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

FString ANoolithTestBootstrap::ManifestPath() const
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	return Assets ? FPaths::Combine(Assets->GetGameDataDir(), TEXT("manifest.json")) : FString();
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

	if (!Game.IsEmpty())
	{
		Run(TEXT("noolith.Game ") + Game);
	}

	// A level: noolith.LoadLevel converts the game first if its data is missing or out of date.
	// manifest.json is written last by the converter, so it marks a finished conversion.
	if (!Level.IsEmpty() || IFileManager::Get().FileExists(*ManifestPath()))
	{
		BuildScene();
		return;
	}

	if (!bConvertIfMissing)
	{
		const FString Message = FString::Printf(TEXT("Noolith: %s hasn't been converted. Run noolith.Convert %s, or tick Convert If Missing on the Noolith Test Bootstrap."), *Game, *Game);
		UE_LOG(LogNoolith, Warning, TEXT("%s"), *Message);
		if (GEngine)
		{
			GEngine->AddOnScreenDebugMessage(-1, 30.0f, FColor::Yellow, Message);
		}
		return;
	}

	Run(TEXT("noolith.Convert ") + Game);
	GetWorldTimerManager().SetTimer(Timer, this, &ANoolithTestBootstrap::WaitForConversion, 2.0f, true);
}

void ANoolithTestBootstrap::WaitForConversion()
{
	if (IFileManager::Get().FileExists(*ManifestPath()))
	{
		GetWorldTimerManager().ClearTimer(Timer);
		BuildScene();
	}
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
