#include "NoolithTestBootstrap.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithLevelActor.h"
#include "NoolithGameUi.h"
#include "NoolithLevelMenu.h"

#include "Engine/Engine.h"
#include "GameFramework/GameModeBase.h"
#include "Kismet/GameplayStatics.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/FileManager.h"
#include "Misc/Paths.h"
#include "TimerManager.h"
#include "UnrealClient.h"
#include "Containers/Ticker.h"
#include "HAL/IConsoleManager.h"
#include "Misc/DateTime.h"

TArray<FString> ANoolithTestBootstrap::OnceCommands;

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
	// Opened from the launcher: "?NoolithGame=cop_original?NoolithLevel=zaton" overrides the
	// defaults; "?NoolithGame=cop_original?NoolithMenu=1" opens that game's own main menu.
	bool bGameMenu = false;
	if (const AGameModeBase* GameMode = GetWorld()->GetAuthGameMode())
	{
		const FString OptionGame = UGameplayStatics::ParseOption(GameMode->OptionsString, TEXT("NoolithGame"));
		const FString OptionLevel = UGameplayStatics::ParseOption(GameMode->OptionsString, TEXT("NoolithLevel"));
		bGameMenu = UGameplayStatics::HasOption(GameMode->OptionsString, TEXT("NoolithMenu"));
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

	if (Level.IsEmpty())
	{
		if (bGameMenu && !Game.IsEmpty())
		{
			// The game's own main menu (New game loads its first level).
			Run(TEXT("noolith.Game ") + Game);
			UNoolithGameUiSubsystem* Ui = UNoolithGameUiSubsystem::Get(GetWorld());
			if (Ui && Ui->OpenMainMenu())
			{
				return;
			}
		}
		// Played without a level chosen (not from the launcher, not by noolith.Test): nothing
		// loads, the launcher picks one.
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
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString MeshDir = Assets ? Assets->GetGameDataDir() / TEXT("meshes") : FString();
	for (FString Model : Models)
	{
		if (Model.IsEmpty())
		{
			continue;
		}
		// Shadow of Chernobyl keeps its weapons outside dynamics ("weapons\lr300\wpn_lr300").
		if (!MeshDir.IsEmpty() && !IFileManager::Get().FileExists(*(MeshDir / Model + TEXT(".nmesh"))))
		{
			const FString Name = FPaths::GetCleanFilename(Model);
			const FString Shadow = TEXT("weapons/") + Name.Replace(TEXT("wpn_"), TEXT("")) / Name;
			if (IFileManager::Get().FileExists(*(MeshDir / Shadow + TEXT(".nmesh"))))
			{
				Model = Shadow;
			}
		}
		Run(TEXT("noolith.SpawnModel ") + Model);
	}
	for (const FString& Command : ExtraCommands)
	{
		if (!Command.IsEmpty())
		{
			Run(Command);
		}
	}
	for (const FString& Command : OnceCommands)
	{
		Run(Command);
	}
	OnceCommands.Empty();
}

// noolith.Shot [seconds] [name]: saves a screenshot of the game, HUD included, after the delay
// (default 5 s) as Saved/Screenshots/<platform>/noolith_<name>.png. noolith.Test ... shot runs it
// once the level has loaded.
static FAutoConsoleCommandWithWorldAndArgs GNoolithShot(
	TEXT("noolith.Shot"),
	TEXT("noolith.Shot [seconds] [name] - save a screenshot of the game, HUD included, after the delay (default 5 s) to Saved/Screenshots"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (!World)
		{
			return;
		}
		const float Delay = Args.Num() > 0 ? FCString::Atof(*Args[0]) : 5.0f;
		const FString Name = Args.Num() > 1 ? Args[1] : FDateTime::Now().ToString(TEXT("%Y%m%d_%H%M%S"));
		const FString File = FPaths::ScreenShotDir() / FString::Printf(TEXT("noolith_%s.png"), *Name);
		// The core ticker runs in real time, so the shot comes even while the game is paused (the menu open).
		FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([File](float) -> bool
		{
			FScreenshotRequest::RequestScreenshot(File, true, false);
			UE_LOG(LogNoolith, Display, TEXT("Noolith: screenshot -> %s"), *File);
			return false;
		}), FMath::Max(Delay, 0.01f));
	}));

// noolith.Later <seconds> <command...>: runs a console command after the delay, in real time (while
// the game is paused too). noolith.Test's cmd=<seconds>:<command> uses it.
static FAutoConsoleCommandWithWorldAndArgs GNoolithLater(
	TEXT("noolith.Later"),
	TEXT("noolith.Later <seconds> <command...> - run a console command after the delay (real time)"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (Args.Num() < 2)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.Later <seconds> <command...>"));
			return;
		}
		const float Delay = FCString::Atof(*Args[0]);
		const TArray<FString> Rest(Args.GetData() + 1, Args.Num() - 1);
		const FString Command = FString::Join(Rest, TEXT(" "));
		const TWeakObjectPtr<UWorld> WeakWorld(World);
		FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([WeakWorld, Command](float) -> bool
		{
			UWorld* LaterWorld = WeakWorld.Get();
			if (LaterWorld && GEngine)
			{
				UE_LOG(LogNoolith, Display, TEXT("Noolith: later: %s"), *Command);
				GEngine->Exec(LaterWorld, *Command);
			}
			return false;
		}), FMath::Max(Delay, 0.01f));
	}));
